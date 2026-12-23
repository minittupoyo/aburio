//! 上限を超えたら古い画像から解放するキャッシュ

use std::{collections::HashMap, sync::Arc};

use gpui::{App, ImageCache, ImageCacheError, ImageCacheItem, RenderImage, Resource, Window};

/// デコード後の画像の合計の上限
const BUDGET: usize = 96 * 1024 * 1024;

struct Entry {
    item: ImageCacheItem,
    /// 最後に描画したフレーム
    used: u64,
}

#[derive(Default)]
pub(super) struct LruImageCache {
    entries: HashMap<Resource, Entry>,
    frame: u64,
}

fn bytes(image: &RenderImage) -> usize {
    (0..image.frame_count())
        .map(|i| {
            let size = image.size(i);
            size.width.0 as usize * size.height.0 as usize * 4
        })
        .sum()
}

/// `(キー, バイト数, 最後に使ったフレーム)`から解放するものを選ぶ。
/// `current`のフレームで使ったものは表示中なので残す
fn evictions<K>(mut images: Vec<(K, usize, u64)>, current: u64, budget: usize) -> Vec<K> {
    let mut total: usize = images.iter().map(|(_, bytes, _)| bytes).sum();
    images.sort_by_key(|&(_, _, used)| used);
    images
        .into_iter()
        .take_while(|&(_, bytes, used)| {
            let over = total > budget && used < current;
            total -= if over { bytes } else { 0 };
            over
        })
        .map(|(key, ..)| key)
        .collect()
}

impl LruImageCache {
    /// フレームの描画を始める前に呼ぶ
    pub fn trim(&mut self, window: &mut Window, cx: &mut App) {
        let loaded = self
            .entries
            .iter()
            .filter_map(|(key, entry)| {
                let image = entry.item.get()?.ok()?;
                Some((key.clone(), bytes(&image), entry.used))
            })
            .collect();
        for key in evictions(loaded, self.frame, BUDGET) {
            if let Some(Ok(image)) = self.entries.remove(&key).and_then(|e| e.item.get()) {
                cx.drop_image(image, Some(window));
            }
        }
        self.frame += 1;
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let entry = self
            .entries
            .entry(resource.clone())
            .or_insert_with(|| Entry {
                item: ImageCacheItem::new(resource, cx),
                used: 0,
            });
        entry.used = self.frame;
        entry.item.use_image(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_oldest_images_except_visible_ones() {
        let images = || vec![("new", 40, 2), ("old", 40, 0), ("visible", 40, 3)];
        assert!(evictions(images(), 3, 120).is_empty());
        assert_eq!(evictions(images(), 3, 90), ["old"]);
        assert_eq!(evictions(images(), 3, 0), ["old", "new"]);
    }
}
