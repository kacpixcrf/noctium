use image::RgbaImage;
use crate::infra::constants::{MAX_VISIBLE_TOASTS, TOAST_DURATION_MS, TOAST_EXIT_DURATION_MS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Account,
    Complete,
    Error,
}

#[derive(Clone)]
pub struct ToastEntry {
    pub id: u64,
    pub title: String,
    pub subtitle: String,
    pub kind: ToastKind,
    pub avatar: Option<RgbaImage>,
    pub elapsed_ms: u64,
    pub hovered: bool,
    pub closing: bool,
    pub closing_elapsed_ms: u64,
}

impl ToastEntry {
    pub fn progress(&self) -> f32 {
        let ratio = self.elapsed_ms as f32 / TOAST_DURATION_MS as f32;
        (1.0 - ratio).clamp(0.0, 1.0)
    }
}

pub struct ToastManager {
    next_id: u64,
    entries: Vec<ToastEntry>,
}

impl Default for ToastManager {
    fn default() -> Self {
        Self { next_id: 1, entries: Vec::new() }
    }
}

impl ToastManager {
    pub fn push(
        &mut self,
        title: String,
        subtitle: String,
        kind: ToastKind,
        avatar: Option<RgbaImage>,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let active_count = self.entries.iter().filter(|entry| !entry.closing).count();
        if active_count >= MAX_VISIBLE_TOASTS
            && let Some(oldest) = self.entries.iter_mut().find(|entry| !entry.closing)
        {
            oldest.closing = true;
            oldest.closing_elapsed_ms = 0;
        }
        self.entries.push(ToastEntry {
            id,
            title,
            subtitle,
            kind,
            avatar,
            elapsed_ms: 0,
            hovered: false,
            closing: false,
            closing_elapsed_ms: 0,
        });
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == id && !entry.closing)
        {
            entry.closing = true;
            entry.closing_elapsed_ms = 0;
            return true;
        }
        false
    }

    pub fn set_hovered(&mut self, id: u64, hovered: bool) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.hovered = hovered;
        }
    }

    pub fn tick(&mut self, delta_ms: u64) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let mut changed = false;
        for entry in &mut self.entries {
            if entry.closing {
                entry.closing_elapsed_ms = entry.closing_elapsed_ms.saturating_add(delta_ms);
                changed = true;
            } else if !entry.hovered {
                entry.elapsed_ms = entry.elapsed_ms.saturating_add(delta_ms);
                if entry.elapsed_ms >= TOAST_DURATION_MS {
                    entry.closing = true;
                    entry.closing_elapsed_ms = 0;
                }
                changed = true;
            }
        }
        let before = self.entries.len();
        self.entries
            .retain(|entry| !entry.closing || entry.closing_elapsed_ms < TOAST_EXIT_DURATION_MS);
        changed || self.entries.len() != before
    }

    pub fn entries(&self) -> &[ToastEntry] {
        &self.entries
    }
}
