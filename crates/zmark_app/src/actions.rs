use gpui::{
    actions, Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, Menu, MenuItem,
    OperatingSystem, OsAction, SystemMenuType,
};
use gpui_component::kbd::Kbd;
use zmark_core::config::{Preferences, ShortcutActionId};
use zmark_core::i18n::SupportedLocale;

actions!(
    zmark,
    [
        ToggleSourceMode,
        ToggleSplitMode,
        TogglePreviewMode,
        TogglePreviewInlineEdit,
        ToggleDrawer,
        ToggleSidebarTab,
        ToggleSettings,
        OpenFileDialog,
        NewDraft,
        SaveFile,
        CloseActiveDoc,
        ExportHtml,
        CancelRename,
        FindInFile,
        CloseFind,
        FindNext,
        FindPrevious,
        UndoSidebarRemoval,
        SourceUndo,
        SourceRedo,
        SourceCopy,
        SourceCut,
        SourcePaste,
        SourceSelectAll,
        SourceDelete,
        SourceBold,
        SourceNumberedList,
        SourceIndent,
        SourceOutdent,
        PreviewOpenLink,
        PreviewCopyLink,
        PreviewCopy,
        PreviewSelectAll,
        NextDocument,
        PreviousDocument,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        OpenAbout,
        CheckForUpdates,
        HideApp,
        HideOtherApps,
        UnhideAllApps,
        QuitApp,
        MenuCopy,
        MenuSelectAll,
        MinimizeWindow,
        ZoomWindow,
        ToggleFullScreen,
        RestoreWelcomeGuide,
        OpenGitHub
    ]
);

/// Jump to an open document by tab position (`Ctrl+1…9`; slot 8 is the last one).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = zmark, no_json)]
pub struct ActivateDocument(pub usize);

/// Initializes built-in default ZMark keybindings (preserving component bindings).
pub fn init_key_bindings(cx: &mut App) {
    sync_key_bindings(&Preferences::default(), cx);
}

/// Ensures ZMark keybindings are installed once (safe in both app startup and tests).
pub fn ensure_key_bindings(preferences: &Preferences, cx: &mut App) {
    let already_loaded = cx
        .key_bindings()
        .borrow()
        .bindings()
        .any(|b| is_managed_zmark_action(b.action()));
    if !already_loaded {
        sync_key_bindings(preferences, cx);
    }
}

/// Rebuilds ZMark's customizable keybindings cleanly without dropping `gpui_component`
/// or fixed modal/editor keybindings.
pub fn sync_key_bindings(preferences: &Preferences, cx: &mut App) {
    let preserved: Vec<KeyBinding> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|b| !is_managed_zmark_action(b.action()))
        .cloned()
        .collect();

    cx.clear_key_bindings();
    if !preserved.is_empty() {
        cx.bind_keys(preserved);
    }

    // Fixed modal / find-input / source-indent bindings (preserved explicitly even on fresh Apps).
    cx.bind_keys([
        KeyBinding::new("escape", CloseFind, Some("FileFind")),
        KeyBinding::new("up", FindPrevious, Some("FileFind > Input")),
        KeyBinding::new("down", FindNext, Some("FileFind > Input")),
        KeyBinding::new("enter", FindNext, Some("FileFind > Input")),
        KeyBinding::new("shift-enter", FindPrevious, Some("FileFind > Input")),
        KeyBinding::new(
            "tab",
            SourceIndent,
            Some("Workspace && !Input && !InlineRename"),
        ),
        KeyBinding::new(
            "shift-tab",
            SourceOutdent,
            Some("Workspace && !Input && !InlineRename"),
        ),
    ]);

    let workspace_ctx = parse_ctx("Workspace && !InlineRename");
    let workspace_no_input_ctx = parse_ctx("Workspace && !Input && !InlineRename");

    let os = cx.platform_info().os;
    let (equals, shifted_equals, plus, minus, zero) = if os == OperatingSystem::Mac {
        ("cmd-=", "cmd-shift-=", "cmd-+", "cmd--", "cmd-0")
    } else {
        ("ctrl-=", "ctrl-shift-=", "ctrl-+", "ctrl--", "ctrl-0")
    };
    cx.bind_keys([
        KeyBinding::new(equals, ZoomIn, None),
        KeyBinding::new(shifted_equals, ZoomIn, None),
        KeyBinding::new(plus, ZoomIn, None),
        KeyBinding::new(minus, ZoomOut, None),
        KeyBinding::new(zero, ResetZoom, None),
    ]);

    if os == OperatingSystem::Mac {
        cx.bind_keys([
            KeyBinding::new("cmd-q", QuitApp, None),
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("cmd-alt-h", HideOtherApps, None),
            KeyBinding::new("cmd-m", MinimizeWindow, None),
            KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        ]);
    }

    // Fixed document-cycling keys. `Cmd+1…3` (Ctrl on Windows/Linux) belong to the
    // view modes, so position jumps use Ctrl on macOS and Alt elsewhere.
    let jump_modifier = if os == OperatingSystem::Mac {
        "ctrl"
    } else {
        "alt"
    };
    let mut document_keys: Vec<(String, Box<dyn Action>)> = vec![
        ("ctrl-tab".into(), Box::new(NextDocument)),
        ("ctrl-shift-tab".into(), Box::new(PreviousDocument)),
    ];
    for slot in 0..9 {
        document_keys.push((
            format!("{jump_modifier}-{}", slot + 1),
            Box::new(ActivateDocument(slot)),
        ));
    }
    let document_keys: Vec<KeyBinding> = document_keys
        .into_iter()
        .filter_map(|(spec, action)| {
            KeyBinding::load(&spec, action, workspace_ctx.clone(), false, None, cx).ok()
        })
        .collect();
    cx.bind_keys(document_keys);
    let mut custom_specs: Vec<(ShortcutActionId, String)> = Vec::new();
    let mut primary_taken: Vec<Keystroke> = Vec::new();

    for action in ShortcutActionId::ALL {
        if !preferences.auto_scroll_enabled
            && action.group() == zmark_core::config::ShortcutGroup::AutoScroll
        {
            continue;
        }
        let spec = preferences.shortcut_spec(action);
        if let Some(ks) = parse_shortcut_spec(spec, os) {
            primary_taken.push(ks);
            custom_specs.push((action, spec.to_string()));
        }
    }

    let mut bindings = Vec::with_capacity(custom_specs.len() + 2);
    for (action, spec) in custom_specs {
        let ctx = match action {
            ShortcutActionId::UndoSidebarRemoval
            | ShortcutActionId::SourceBold
            | ShortcutActionId::SourceNumberedList => workspace_no_input_ctx.clone(),
            ShortcutActionId::FindInFile
            | ShortcutActionId::FindNext
            | ShortcutActionId::FindPrevious => workspace_ctx.clone(),
            _ => None,
        };
        let Some(action) = boxed_action(action) else {
            continue;
        };
        if let Ok(binding) = KeyBinding::load(&spec, action, ctx, false, None, cx) {
            bindings.push(binding);
        }
    }

    // Keep F3 / Shift+F3 fallback aliases active unless claimed by a custom shortcut.
    for action in [ShortcutActionId::FindNext, ShortcutActionId::FindPrevious] {
        if let Some(fallback) = action.secondary_fallback_spec() {
            if let Some(fallback_ks) = parse_shortcut_spec(fallback, os) {
                let is_taken = primary_taken
                    .iter()
                    .any(|taken| same_keystroke(taken, &fallback_ks));
                if is_taken {
                    continue;
                }
                let Some(action) = boxed_action(action) else {
                    continue;
                };
                if let Ok(binding) =
                    KeyBinding::load(fallback, action, workspace_ctx.clone(), false, None, cx)
                {
                    bindings.push(binding);
                }
            }
        }
    }

    cx.bind_keys(bindings);
    sync_app_menus(preferences.locale, cx);
}

/// Installs the native macOS/application menu bar in the active locale.
pub fn sync_app_menus(locale: SupportedLocale, cx: &mut App) {
    let zh = locale.resolve() == SupportedLocale::ZhCn;
    let window_menu = if zh { "窗口" } else { "Window" };
    cx.set_menus(vec![
        Menu::new("ZMark").items([
            MenuItem::action(if zh { "关于 ZMark" } else { "About ZMark" }, OpenAbout),
            MenuItem::action(
                if zh {
                    "检查更新…"
                } else {
                    "Check for Updates…"
                },
                CheckForUpdates,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "设置…" } else { "Settings…" }, ToggleSettings),
            MenuItem::separator(),
            MenuItem::os_submenu(
                if zh { "服务" } else { "Services" },
                SystemMenuType::Services,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "隐藏 ZMark" } else { "Hide ZMark" }, HideApp),
            MenuItem::action(if zh { "隐藏其他" } else { "Hide Others" }, HideOtherApps),
            MenuItem::action(if zh { "全部显示" } else { "Show All" }, UnhideAllApps),
            MenuItem::separator(),
            MenuItem::action(if zh { "退出 ZMark" } else { "Quit ZMark" }, QuitApp),
        ]),
        Menu::new(if zh { "文件" } else { "File" }).items([
            MenuItem::action(if zh { "新建草稿" } else { "New Draft" }, NewDraft),
            MenuItem::action(
                if zh {
                    "打开文件…"
                } else {
                    "Open File…"
                },
                OpenFileDialog,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "保存" } else { "Save" }, SaveFile),
            MenuItem::action(
                if zh {
                    "导出为 HTML…"
                } else {
                    "Export HTML…"
                },
                ExportHtml,
            ),
            MenuItem::separator(),
            MenuItem::action(
                if zh {
                    "关闭当前文档"
                } else {
                    "Close Document"
                },
                CloseActiveDoc,
            ),
        ]),
        Menu::new(if zh { "编辑" } else { "Edit" }).items([
            MenuItem::os_action(if zh { "撤销" } else { "Undo" }, SourceUndo, OsAction::Undo),
            MenuItem::os_action(if zh { "重做" } else { "Redo" }, SourceRedo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(if zh { "剪切" } else { "Cut" }, SourceCut, OsAction::Cut),
            MenuItem::os_action(if zh { "复制" } else { "Copy" }, MenuCopy, OsAction::Copy),
            MenuItem::os_action(
                if zh { "粘贴" } else { "Paste" },
                SourcePaste,
                OsAction::Paste,
            ),
            MenuItem::os_action(
                if zh { "全选" } else { "Select All" },
                MenuSelectAll,
                OsAction::SelectAll,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "加粗" } else { "Bold" }, SourceBold),
            MenuItem::action(
                if zh { "有序列表" } else { "Numbered List" },
                SourceNumberedList,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "查找…" } else { "Find…" }, FindInFile),
            MenuItem::action(if zh { "查找下一个" } else { "Find Next" }, FindNext),
            MenuItem::action(
                if zh {
                    "查找上一个"
                } else {
                    "Find Previous"
                },
                FindPrevious,
            ),
        ]),
        Menu::new(if zh { "视图" } else { "View" }).items([
            MenuItem::action(
                if zh { "源码模式" } else { "Source Mode" },
                ToggleSourceMode,
            ),
            MenuItem::action(if zh { "分栏模式" } else { "Split Mode" }, ToggleSplitMode),
            MenuItem::action(
                if zh { "预览模式" } else { "Preview Mode" },
                TogglePreviewMode,
            ),
            MenuItem::action(
                if zh {
                    "预览中点击编辑"
                } else {
                    "Edit in Preview"
                },
                TogglePreviewInlineEdit,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "切换侧栏" } else { "Toggle Sidebar" }, ToggleDrawer),
            MenuItem::action(
                if zh {
                    "切换文件与大纲"
                } else {
                    "Switch Files & Outline"
                },
                ToggleSidebarTab,
            ),
            MenuItem::separator(),
            MenuItem::action(
                if zh {
                    "上一个文档"
                } else {
                    "Previous Document"
                },
                PreviousDocument,
            ),
            MenuItem::action(
                if zh {
                    "下一个文档"
                } else {
                    "Next Document"
                },
                NextDocument,
            ),
            MenuItem::separator(),
            MenuItem::action(if zh { "放大" } else { "Zoom In" }, ZoomIn),
            MenuItem::action(if zh { "缩小" } else { "Zoom Out" }, ZoomOut),
            MenuItem::action(if zh { "实际大小" } else { "Actual Size" }, ResetZoom),
            MenuItem::separator(),
            MenuItem::action(
                if zh {
                    "切换全屏"
                } else {
                    "Toggle Full Screen"
                },
                ToggleFullScreen,
            ),
        ]),
        Menu::new(window_menu).items([
            MenuItem::action(if zh { "最小化" } else { "Minimize" }, MinimizeWindow),
            MenuItem::action(if zh { "缩放" } else { "Zoom" }, ZoomWindow),
        ]),
        Menu::new(if zh { "帮助" } else { "Help" }).items([
            MenuItem::action(
                if zh { "欢迎引导" } else { "Welcome Guide" },
                RestoreWelcomeGuide,
            ),
            MenuItem::action(
                if zh {
                    "访问 GitHub 仓库"
                } else {
                    "Visit GitHub Repository"
                },
                OpenGitHub,
            ),
        ]),
    ]);
    if zh {
        gpui_component::menu::set_window_menu(window_menu, cx);
    }
}

fn parse_ctx(expr: &'static str) -> Option<std::rc::Rc<KeyBindingContextPredicate>> {
    KeyBindingContextPredicate::parse(expr).ok().map(Into::into)
}

fn boxed_action(action: ShortcutActionId) -> Option<Box<dyn Action>> {
    Some(match action {
        // These depend on the active reader, input focus and key repeat. Dispatch
        // them locally before editor navigation, never as application-wide keys.
        ShortcutActionId::ToggleAutoScroll
        | ShortcutActionId::TogglePreviewAutoScroll
        | ShortcutActionId::AutoScrollFaster
        | ShortcutActionId::AutoScrollSlower => return None,
        ShortcutActionId::OpenFileDialog => Box::new(OpenFileDialog),
        ShortcutActionId::NewDraft => Box::new(NewDraft),
        ShortcutActionId::SaveFile => Box::new(SaveFile),
        ShortcutActionId::CloseActiveDoc => Box::new(CloseActiveDoc),
        ShortcutActionId::ExportHtml => Box::new(ExportHtml),
        ShortcutActionId::ToggleDrawer => Box::new(ToggleDrawer),
        ShortcutActionId::ToggleSidebarTab => Box::new(ToggleSidebarTab),
        ShortcutActionId::UndoSidebarRemoval => Box::new(UndoSidebarRemoval),
        ShortcutActionId::ToggleSourceMode => Box::new(ToggleSourceMode),
        ShortcutActionId::ToggleSplitMode => Box::new(ToggleSplitMode),
        ShortcutActionId::TogglePreviewMode => Box::new(TogglePreviewMode),
        ShortcutActionId::TogglePreviewInlineEdit => Box::new(TogglePreviewInlineEdit),
        ShortcutActionId::ToggleSettings => Box::new(ToggleSettings),
        ShortcutActionId::FindInFile => Box::new(FindInFile),
        ShortcutActionId::FindNext => Box::new(FindNext),
        ShortcutActionId::FindPrevious => Box::new(FindPrevious),
        ShortcutActionId::SourceBold => Box::new(SourceBold),
        ShortcutActionId::SourceNumberedList => Box::new(SourceNumberedList),
    })
}

fn is_managed_zmark_action(action: &dyn Action) -> bool {
    let name = action.name();
    matches!(
        name,
        "zmark::ToggleSourceMode"
            | "zmark::ToggleSplitMode"
            | "zmark::TogglePreviewMode"
            | "zmark::TogglePreviewInlineEdit"
            | "zmark::ToggleDrawer"
            | "zmark::ToggleSidebarTab"
            | "zmark::ToggleSettings"
            | "zmark::OpenFileDialog"
            | "zmark::NewDraft"
            | "zmark::SaveFile"
            | "zmark::CloseActiveDoc"
            | "zmark::ExportHtml"
            | "zmark::FindInFile"
            | "zmark::CloseFind"
            | "zmark::FindNext"
            | "zmark::FindPrevious"
            | "zmark::UndoSidebarRemoval"
            | "zmark::SourceBold"
            | "zmark::SourceNumberedList"
            | "zmark::SourceIndent"
            | "zmark::SourceOutdent"
            | "zmark::NextDocument"
            | "zmark::PreviousDocument"
            | "zmark::ActivateDocument"
            | "zmark::ZoomIn"
            | "zmark::ZoomOut"
            | "zmark::ResetZoom"
            | "zmark::QuitApp"
            | "zmark::HideApp"
            | "zmark::HideOtherApps"
            | "zmark::MinimizeWindow"
            | "zmark::ToggleFullScreen"
    )
}

/// Parses a configured shortcut specification (`""` -> `None`).
pub fn parse_shortcut_spec(spec: &str, os: OperatingSystem) -> Option<Keystroke> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    Keystroke::parse_with_os(trimmed, os).ok()
}

/// Formats an active shortcut specification via `gpui_component::kbd::Kbd::format`.
pub fn format_shortcut_spec(spec: &str, os: OperatingSystem) -> Option<String> {
    parse_shortcut_spec(spec, os).map(|ks| Kbd::format(&ks))
}

/// Returns the formatted active shortcut hint for `action`, or `None` if unbound.
pub fn shortcut_display_for_action(
    preferences: &Preferences,
    action: ShortcutActionId,
    os: OperatingSystem,
) -> Option<String> {
    format_shortcut_spec(preferences.shortcut_spec(action), os)
}

/// Returns `label (shortcut)` when bound, or `label` when unbound.
pub fn label_with_shortcut(
    label: &str,
    preferences: &Preferences,
    action: ShortcutActionId,
    os: OperatingSystem,
) -> String {
    match shortcut_display_for_action(preferences, action, os) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_string(),
    }
}

/// Returns whether two GPUI keystrokes represent the same physical shortcut.
pub fn same_keystroke(a: &Keystroke, b: &Keystroke) -> bool {
    a.modifiers.platform == b.modifiers.platform
        && a.modifiers.control == b.modifiers.control
        && a.modifiers.alt == b.modifiers.alt
        && a.modifiers.shift == b.modifiers.shift
        && a.key.eq_ignore_ascii_case(&b.key)
}

/// Normalizes a recorded `Keystroke` into a persistable GPUI spec string if valid as
/// a global shortcut (requires `Cmd`/`Ctrl`/`Alt` or a function key `F1`..`F35`),
/// returning the matching default spec string when equivalent so defaults stay sparse.
/// Only reader-local actions also accept their plain navigation or space keys.
pub fn recordable_shortcut_spec(
    keystroke: &Keystroke,
    default_spec: &str,
    os: OperatingSystem,
) -> Option<String> {
    if keystroke.is_modifier_key() || keystroke.key.is_empty() {
        return None;
    }
    let has_primary_mod =
        keystroke.modifiers.platform || keystroke.modifiers.control || keystroke.modifiers.alt;
    let reading_key = !keystroke.modifiers.shift
        && matches!(
            (default_spec, keystroke.key.as_str()),
            ("up" | "down", "up" | "down") | ("space", "space")
        );
    if !has_primary_mod && !reading_key && !is_function_key(&keystroke.key) {
        return None;
    }
    let mut normalized = keystroke.clone();
    normalized.key = normalized.key.to_ascii_lowercase();
    normalized.key_char = None;
    normalized.modifiers.function = false;

    if let Some(default_ks) = parse_shortcut_spec(default_spec, os) {
        if same_keystroke(&normalized, &default_ks) {
            return Some(default_spec.to_string());
        }
    }
    Some(normalized.unparse(os))
}

/// Finds an existing customizable action using the same shortcut keystroke.
pub fn find_shortcut_conflict(
    preferences: &Preferences,
    target: ShortcutActionId,
    candidate: &Keystroke,
    os: OperatingSystem,
) -> Option<ShortcutActionId> {
    ShortcutActionId::ALL.into_iter().find(|&other| {
        other != target
            && parse_shortcut_spec(preferences.shortcut_spec(other), os)
                .is_some_and(|ks| same_keystroke(&ks, candidate))
    })
}

fn is_function_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=35).contains(&n))
}
