use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

pub fn install(prefs: super::Preferences) {
    let main = MainThreadMarker::new().expect("macOS menu requires the main thread");
    let bar = NSMenu::new(main);
    let submenu = |name: &str| {
        let group = NSMenuItem::new(main);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(name));
        bar.addItem(&group);
        group.setSubmenu(Some(&menu));
        menu
    };
    let app = submenu("栈桥-StackPier");
    let edit = submenu(prefs.label("编辑", "Edit"));
    for (menu, title, action, key) in [
        (
            &app,
            prefs.label("隐藏 栈桥-StackPier", "Hide 栈桥-StackPier"),
            sel!(hide:),
            "h",
        ),
        (
            &app,
            prefs.label("退出 栈桥-StackPier", "Quit 栈桥-StackPier"),
            sel!(terminate:),
            "q",
        ),
        (&edit, prefs.label("撤销", "Undo"), sel!(undo:), "z"),
        (&edit, prefs.label("剪切", "Cut"), sel!(cut:), "x"),
        (&edit, prefs.label("复制", "Copy"), sel!(copy:), "c"),
        (&edit, prefs.label("粘贴", "Paste"), sel!(paste:), "v"),
        (
            &edit,
            prefs.label("全选", "Select All"),
            sel!(selectAll:),
            "a",
        ),
    ] {
        // SAFETY: These are standard one-sender AppKit actions resolved via the responder chain.
        unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            );
        }
    }
    NSApplication::sharedApplication(main).setMainMenu(Some(&bar));
}
