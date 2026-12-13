//! 按下状态与拦截配对各用一套。普通 VK 只改一个原子字，不再同时修改并发散列表。
//! 只保存键本身，不靠这些位发布其他数据；热重载与工作队列仍用独立的代次同步。
use smallvec::SmallVec;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Default)]
pub(super) struct KeySet {
    words: [AtomicU64; 4],
    // 历史配置、测试或扩展事件可能包含大于 255 的键，不能截断后碰撞到普通键。
    wide: scc::HashSet<u32>,
}

#[inline]
fn word_bit(vk: u32) -> Option<(usize, u64)> {
    (vk < 256).then(|| ((vk / 64) as usize, 1u64 << (vk % 64)))
}

/// 构造组合索引时不需要原子写。超范围键在匹配时走精确检查。
pub(super) fn keys_to_bits(keys: &[u32]) -> [u64; 4] {
    let mut bits = [0; 4];
    for &vk in keys {
        if let Some((i, mask)) = word_bit(vk) {
            bits[i] |= mask;
        }
    }
    bits
}

impl KeySet {
    /// true 是新按下沿。原子的旧值同时给出边沿，无需再读一次。
    #[inline]
    pub fn insert(&self, vk: u32) -> bool {
        match word_bit(vk) {
            Some((i, mask)) => self.words[i].fetch_or(mask, Relaxed) & mask == 0,
            None => self.wide.insert_sync(vk).is_ok(),
        }
    }

    #[inline]
    pub fn remove(&self, vk: u32) -> bool {
        match word_bit(vk) {
            Some((i, mask)) => self.words[i].fetch_and(!mask, Relaxed) & mask != 0,
            None => self.wide.remove_sync(&vk).is_some(),
        }
    }

    #[inline]
    pub fn contains(&self, vk: u32) -> bool {
        match word_bit(vk) {
            Some((i, mask)) => self.words[i].load(Relaxed) & mask != 0,
            None => self.wide.contains_sync(&vk),
        }
    }

    #[inline]
    pub fn snapshot(&self) -> [u64; 4] {
        std::array::from_fn(|i| self.words[i].load(Relaxed))
    }

    /// 对同一次组合匹配/清理使用同一份常规键快照，扩展键仍查原值。
    pub fn contains_all(&self, bits: &[u64; 4], keys: &[u32]) -> bool {
        keys.iter().all(|&vk| match word_bit(vk) {
            Some((i, mask)) => bits[i] & mask != 0,
            None => self.wide.contains_sync(&vk),
        })
    }

    /// SHIFT/CTRL/ALT（含左右键）和左右 WIN；主键本身不作为待松修饰键。
    pub fn modifiers_except(&self, main: u32) -> SmallVec<[u32; 8]> {
        const MODIFIERS: [u32; 11] = [
            0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5,
        ];
        let bits = self.snapshot();
        MODIFIERS
            .into_iter()
            .filter(|&vk| vk != main && bits[vk as usize / 64] & (1u64 << (vk % 64)) != 0)
            .collect()
    }

    pub fn clear(&self) {
        for word in &self.words {
            word.store(0, Relaxed);
        }
        self.wide.clear_sync();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.snapshot()
            .iter()
            .map(|v| v.count_ones() as usize)
            .sum::<usize>()
            + self.wide.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_edges_match_reference_including_wide_and_word_boundaries() {
        let keys = KeySet::default();
        let mut reference = std::collections::HashSet::new();
        for k in (0..=258).chain([u32::MAX, 0, 63, 64, 127, 128, 191, 192, 255, 256]) {
            assert_eq!(keys.insert(k), reference.insert(k));
            assert_eq!(keys.insert(k), reference.insert(k));
            assert_eq!(keys.len(), reference.len());
            assert!(keys.contains(k));
        }
        assert_eq!(keys.snapshot(), [u64::MAX; 4]);
        assert!(keys.contains_all(&keys.snapshot(), &[0, 64, 256, u32::MAX]));
        assert_eq!(
            &keys.modifiers_except(0x11)[..],
            &[0x10, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5]
        );
        for k in (0..=255).rev() {
            assert_eq!(keys.remove(k), reference.remove(&k));
            assert_eq!(keys.remove(k), reference.remove(&k));
        }
        assert_eq!(keys.snapshot(), [0; 4]);
        assert!(!keys.contains_all(&keys.snapshot(), &[0, 256]));
        assert!(keys.contains(256) && keys.contains(u32::MAX));
        keys.clear();
        assert_eq!(keys.len(), 0);
        assert!(!keys.remove(u32::MAX));
    }
}
