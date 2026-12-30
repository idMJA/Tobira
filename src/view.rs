//! View function for the app.
//! Under `rune dev`, edits to function bodies in this file patch live without restarting.

use rune::{Cx, El};

use crate::app::State;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    crate::ui::view(s, cx)
}
