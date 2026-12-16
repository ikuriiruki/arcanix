//! UI-thread resources. A package shares decoded handles across its windows;
//! each window gets a separate numeric edit draft and pointer sequence.
use super::{ImageTable, prepare::ImageCache};
use crate::plugin_ui::{Epoch, FocusKey};
use std::{cell::RefCell, rc::Rc};

/// Construct once per loaded package/window, not in every call to element.
/// Use other_window for another view of the same package; discard on reload.
pub struct ViewState {
    pub(super) images: Rc<ImageCache>,
    draft: RefCell<Option<Draft>>,
    // Pointer identities avoid recycling a counter value while widget trees
    // can still hold last frame's stamps.
    pointer: RefCell<Rc<()>>,
}

struct Draft {
    id: FocusKey,
    epoch: Epoch,
    basis: f64,
    text: String,
}

impl ViewState {
    pub fn new(images: &ImageTable) -> Self {
        Self::with_images(Rc::new(ImageCache::new(images)))
    }

    pub fn other_window(&self) -> Self {
        Self::with_images(self.images.clone())
    }

    fn with_images(images: Rc<ImageCache>) -> Self {
        Self {
            images,
            draft: RefCell::new(None),
            pointer: RefCell::new(Rc::new(())),
        }
    }

    pub(super) fn pointer(&self) -> Rc<()> {
        self.pointer.borrow().clone()
    }

    pub(super) fn cancel_pointer(&self) {
        self.pointer.replace(Rc::new(()));
    }

    pub(super) fn draft(&self, id: &FocusKey, epoch: &Epoch, basis: f64) -> Option<String> {
        self.draft
            .borrow()
            .as_ref()
            .filter(|d| &d.id == id && d.epoch.same_window(epoch) && d.basis == basis)
            .map(|d| d.text.clone())
    }

    pub(super) fn set_draft(&self, id: FocusKey, epoch: Epoch, basis: f64, text: String) {
        self.draft.replace(Some(Draft {
            id,
            epoch,
            basis,
            text,
        }));
    }

    pub(super) fn clear_draft(&self, focus: Option<&FocusKey>) {
        let mut draft = self.draft.borrow_mut();
        if draft.as_ref().is_some_and(|d| Some(&d.id) != focus) {
            *draft = None
        }
    }
}
