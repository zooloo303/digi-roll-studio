//! Shared by the horizontal sample keyboard and the vertical piano roll.
use eframe::egui::{PointerButton, Response};

#[derive(Default)]
pub(super) struct KeyGesture {
    pub held: Option<u8>,
}

impl KeyGesture {
    /// Fire on primary press and each change of key during a glide. A drag
    /// starting elsewhere (notably a note edit) cannot become a key press.
    pub fn update(&mut self, response: &Response, hit: Option<u8>) -> Option<u8> {
        let (pressed, down) = response.ctx.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.primary_down(),
            )
        });
        let captured = response.is_pointer_button_down_on() && down;
        if pressed {
            self.held = if captured { hit } else { None };
            if captured || response.clicked_by(PointerButton::Primary) {
                return hit;
            }
        } else if !captured {
            self.held = None;
        } else if self.held.is_some() && hit.is_some() && hit != self.held {
            self.held = hit;
            return hit;
        }
        None
    }
}
