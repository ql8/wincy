use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::clipboard::{self, Payload};

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or_default()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub hotkey: String,
    #[serde(rename = "maxItems")]
    pub max_items: usize,
    #[serde(rename = "maxTextLength")]
    pub max_text_length: usize,
    #[serde(rename = "pasteAutomatically")]
    pub paste_automatically: bool,
    #[serde(rename = "showPreviewPane")]
    pub show_preview_pane: bool,
    #[serde(rename = "launchAtLogin")]
    pub launch_at_login: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "Control+Shift+V".into(),
            max_items: 200,
            max_text_length: 50000,
            paste_automatically: true,
            show_preview_pane: true,
            launch_at_login: false,
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let file = dir.join("settings.json");
        let merged = fs::read_to_string(&file)
            .ok()
            .and_then(|content| serde_json::from_str::<Settings>(&content).ok());
        merged.unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        let _ = fs::create_dir_all(dir);
        if let Ok(content) = serde_json::to_string_pretty(self) {
            let _ = fs::write(dir.join("settings.json"), content);
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub hash: String,
    pub kind: String,
    pub pinned: bool,
    #[serde(rename = "createdAt")]
    pub created_at: u64,
    pub text: String,
    pub html: String,
    pub rtf: String,
    #[serde(rename = "imagePath")]
    pub image_path: String,
    pub thumb: String,
    pub bytes: usize,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Serialize)]
pub struct ItemView {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub pinned: bool,
    #[serde(rename = "createdAt")]
    pub created_at: u64,
    pub text: String,
    pub thumb: String,
    pub bytes: usize,
    pub width: u32,
    pub height: u32,
}

pub struct HistoryStore {
    pub images_dir: PathBuf,
    file: PathBuf,
    pub items: Vec<Item>,
    pub max_items: usize,
    max_text_length: usize,
}

impl HistoryStore {
    pub fn new(dir: PathBuf, max_items: usize, max_text_length: usize) -> Self {
        let images_dir = dir.join("images");
        let _ = fs::create_dir_all(&images_dir);
        let file = dir.join("history.json");
        let mut store = Self {
            images_dir,
            file,
            items: Vec::new(),
            max_items,
            max_text_length,
        };
        store.load();
        store.sort_pinned();
        store.save();
        store
    }

    fn load(&mut self) {
        if let Ok(content) = fs::read_to_string(&self.file) {
            if let Ok(parsed) = serde_json::from_str::<Vec<Item>>(&content) {
                self.items = parsed;
            }
        }
        let known: Vec<String> = self
            .items
            .iter()
            .filter(|item| item.kind == "image")
            .map(|item| item.id.clone())
            .collect();
        if let Ok(entries) = fs::read_dir(&self.images_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let id = name.trim_end_matches(".png").to_string();
                if !known.contains(&id) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    pub fn save(&self) {
        if let Ok(content) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(&self.file, content);
        }
    }

    pub fn add(&mut self, payload: Payload) -> Option<Item> {
        if payload.is_image {
            return self.add_image(payload);
        }
        if payload.text.len() > self.max_text_length {
            return None;
        }
        if let Some(index) = self.items.iter().position(|item| item.hash == payload.hash) {
            let mut item = self.items.remove(index);
            item.created_at = now_millis();
            self.insert(item);
            self.save();
            return self.items.iter().find(|item| item.hash == payload.hash).cloned();
        }
        let item = Item {
            id: uuid::Uuid::new_v4().to_string(),
            hash: payload.hash,
            kind: "text".into(),
            pinned: false,
            created_at: now_millis(),
            text: payload.text,
            html: payload.html,
            rtf: payload.rtf,
            image_path: String::new(),
            thumb: String::new(),
            bytes: 0,
            width: 0,
            height: 0,
        };
        self.insert(item.clone());
        self.trim();
        self.save();
        Some(item)
    }

    fn add_image(&mut self, payload: Payload) -> Option<Item> {
        if let Some(index) = self.items.iter().position(|item| item.hash == payload.hash) {
            let mut item = self.items.remove(index);
            item.created_at = now_millis();
            self.insert(item);
            self.save();
            return self.items.iter().find(|item| item.hash == payload.hash).cloned();
        }
        let id = uuid::Uuid::new_v4().to_string();
        let image_path = self.images_dir.join(format!("{id}.png"));
        if fs::write(&image_path, &payload.png).is_err() {
            return None;
        }
        let item = Item {
            id,
            hash: payload.hash,
            kind: "image".into(),
            pinned: false,
            created_at: now_millis(),
            text: String::new(),
            html: String::new(),
            rtf: String::new(),
            image_path: image_path.to_string_lossy().to_string(),
            thumb: thumbnail(&payload.png),
            bytes: payload.png.len(),
            width: payload.width,
            height: payload.height,
        };
        self.insert(item.clone());
        self.trim();
        self.save();
        Some(item)
    }

    fn insert(&mut self, item: Item) {
        if item.pinned {
            let at = self.items.iter().position(|existing| !existing.pinned).unwrap_or(self.items.len());
            self.items.insert(at, item);
        } else {
            self.items.insert(0, item);
        }
        self.sort_pinned();
    }

    // 固定项必须成组排在列表最前面，否则新复制的内容会插在它们上面。
    fn sort_pinned(&mut self) {
        self.items.sort_by(|a, b| b.pinned.cmp(&a.pinned));
    }

    fn trim(&mut self) {
        while self.items.len() > self.max_items {
            let index = self.items.iter().rposition(|item| !item.pinned);
            match index {
                Some(index) => {
                    let removed = self.items.remove(index);
                    if !removed.image_path.is_empty() {
                        let _ = fs::remove_file(&removed.image_path);
                    }
                }
                None => break,
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn image_path(&self, id: &str) -> Option<PathBuf> {
        let item = self.get(id)?;
        if item.kind != "image" || item.image_path.is_empty() {
            return None;
        }
        Some(PathBuf::from(&item.image_path))
    }

    pub fn touch(&mut self, id: &str) {
        let index = match self.items.iter().position(|item| item.id == id) {
            Some(index) => index,
            None => return,
        };
        if index == 0 {
            return;
        }
        let mut item = self.items.remove(index);
        item.created_at = now_millis();
        self.insert(item);
        self.save();
    }

    pub fn toggle_pin(&mut self, id: &str) -> bool {
        let index = match self.items.iter().position(|item| item.id == id) {
            Some(index) => index,
            None => return false,
        };
        let mut item = self.items.remove(index);
        item.pinned = !item.pinned;
        self.insert(item);
        self.save();
        true
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let index = match self.items.iter().position(|item| item.id == id) {
            Some(index) => index,
            None => return false,
        };
        let removed = self.items.remove(index);
        if !removed.image_path.is_empty() {
            let _ = fs::remove_file(&removed.image_path);
        }
        self.save();
        true
    }

    pub fn clear(&mut self, all: bool) {
        if all {
            for item in &self.items {
                if !item.image_path.is_empty() {
                    let _ = fs::remove_file(&item.image_path);
                }
            }
            self.items.clear();
        } else {
            let mut kept = Vec::new();
            for item in self.items.drain(..) {
                if item.pinned {
                    kept.push(item);
                } else if !item.image_path.is_empty() {
                    let _ = fs::remove_file(&item.image_path);
                }
            }
            self.items = kept;
        }
        self.save();
    }

    pub fn views(&self) -> Vec<ItemView> {
        self.items
            .iter()
            .map(|item| ItemView {
                id: item.id.clone(),
                kind: item.kind.clone(),
                pinned: item.pinned,
                created_at: item.created_at,
                text: if item.kind == "image" {
                    String::new()
                } else {
                    item.text.clone()
                },
                thumb: item.thumb.clone(),
                bytes: item.bytes,
                width: item.width,
                height: item.height,
            })
            .collect()
    }
}

fn thumbnail(png: &[u8]) -> String {
    let Ok(decoded) = image::load_from_memory(png) else {
        return String::new();
    };
    let thumb = decoded.thumbnail(96, 96);
    let mut buffer: Vec<u8> = Vec::new();
    if thumb
        .write_to(&mut Cursor::new(&mut buffer), image::ImageFormat::Png)
        .is_err()
    {
        return String::new();
    }
    format!("data:image/png;base64,{}", BASE64.encode(&buffer))
}

pub fn write_item_to_clipboard(item: &Item) {
    let Some(clipboard) = clipboard::Clipboard::open() else {
        return;
    };
    clipboard.empty();
    if item.kind == "image" {
        if let Ok(png) = fs::read(&item.image_path) {
            if let Some(dib) = clipboard::png_to_dib(&png) {
                clipboard.set_raw(8, &dib);
            }
        }
    } else {
        clipboard.set_text(&item.text);
        if !item.html.is_empty() {
            let format = clipboard.html_format_id();
            clipboard.set_raw(format, item.html.as_bytes());
        }
        if !item.rtf.is_empty() {
            let format = clipboard.rtf_format_id();
            clipboard.set_raw(format, item.rtf.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(text: &str) -> Payload {
        Payload {
            hash: format!("text:{text}"),
            is_image: false,
            text: text.into(),
            html: String::new(),
            rtf: String::new(),
            png: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    fn test_store() -> (HistoryStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("wincy-pin-{}", uuid::Uuid::new_v4()));
        (HistoryStore::new(dir.clone(), 20, 50000), dir)
    }

    fn ids(store: &HistoryStore) -> Vec<String> {
        store.views().iter().map(|view| view.id.clone()).collect()
    }

    #[test]
    fn pinned_items_stay_above_new_and_recopied_items() {
        let (mut store, dir) = test_store();
        store.add(payload("first"));
        let pinned = store.add(payload("pinned")).unwrap();
        let last = store.add(payload("last")).unwrap();

        assert!(store.toggle_pin(&pinned.id));
        assert_eq!(ids(&store), vec![pinned.id.clone(), last.id, store.items[2].id.clone()]);

        let newer = store.add(payload("newer")).unwrap();
        assert_eq!(ids(&store)[0], pinned.id);

        store.add(payload("first"));
        assert_eq!(ids(&store)[0], pinned.id, "recopied item must not precede pinned item");

        store.touch(&newer.id);
        assert_eq!(ids(&store)[0], pinned.id, "pasted item must not precede pinned item");

        let mut reloaded = HistoryStore::new(dir.clone(), 20, 50000);
        assert_eq!(ids(&reloaded)[0], pinned.id);
        assert!(reloaded.toggle_pin(&pinned.id));
        assert_eq!(ids(&reloaded)[0], pinned.id);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn loading_existing_history_groups_pinned_items_first() {
        let (mut store, dir) = test_store();
        let pinned = store.add(payload("pinned")).unwrap();
        store.items[0].pinned = true;
        store.add(payload("newer"));
        store.save();

        let reloaded = HistoryStore::new(dir.clone(), 20, 50000);
        assert_eq!(ids(&reloaded)[0], pinned.id);
        assert!(reloaded.views()[0].pinned);
        let _ = fs::remove_dir_all(dir);
    }
}
