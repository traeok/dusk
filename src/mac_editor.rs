//! NSH hosts the multiline input as a native NSTextView. AppKit would
//! otherwise handle secondary clicks there before NSH sees them.
use block2::RcBlock;
use nsh_platform_macos::{
    objc2::{MainThreadMarker, Message, rc::Retained, runtime::AnyObject},
    objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSTextView},
    objc2_foundation::{NSRange, NSRunLoop},
};
use std::ptr::NonNull;

pub struct EditorMenu(Retained<AnyObject>);

impl EditorMenu {
    pub fn install() -> Option<Self> {
        let mt = MainThreadMarker::new()?;
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit retains its event for the duration of this call.
            let e = unsafe { event.as_ref() };
            if (e.r#type() == NSEventType::RightMouseDown
                || e.modifierFlags().contains(NSEventModifierFlags::Control))
                && route_click(mt, e).is_some()
            {
                return std::ptr::null_mut();
            }
            event.as_ptr()
        });
        let mask = NSEventMask::RightMouseDown | NSEventMask::LeftMouseDown;
        // SAFETY: AppKit copies the block and calls it on the main thread.
        // The guard removes the local monitor on that thread after run_app.
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) }.map(Self)
    }
}

impl Drop for EditorMenu {
    fn drop(&mut self) {
        // SAFETY: this token belongs to this monitor and is removed once.
        unsafe { NSEvent::removeMonitor(&self.0) }
    }
}

fn route_click(mt: MainThreadMarker, event: &NSEvent) -> Option<()> {
    let window = event.window(mt)?;
    let root = window.initialFirstResponder()?;
    let point = event.locationInWindow();
    let hit = window.contentView()?.hitTest(point)?;
    let text = hit.downcast_ref::<NSTextView>()?;
    if !text.isEditable() || text.isFieldEditor() || !text.isDescendantOf(&root) {
        return None;
    }
    window.makeFirstResponder(Some(text));
    let selection = text.selectedRange();
    let index = text.characterIndexForInsertionAtPoint(text.convertPoint_fromView(point, None));
    if index < selection.location || index > selection.location + selection.length {
        text.setSelectedRange(NSRange::new(index, 0));
    }
    // Give the original coordinates to the same NSH context menu handler
    // used by the sidebar. Consume the event to avoid a second system menu.
    // Let TextKit deliver its selection change before taking a snapshot.
    let event = event.retain();
    let forward = RcBlock::new(move || root.rightMouseDown(&event));
    // SAFETY: the main run loop copies this block and owns both objects.
    unsafe { NSRunLoop::mainRunLoop().performBlock(&forward) };
    Some(())
}
