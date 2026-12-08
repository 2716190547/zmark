use zmark_app::state::format_mtime;
use zmark_app::views::preview::should_wrap_code_block;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Unit tests for `should_wrap_code_block` pure function (soft-wrap by default,
/// preserving horizontal scroll for explicit diagram tags or fixed-layout ASCII/Unicode diagrams).
#[test]
fn test_should_wrap_code_block_rules_and_case_trim_insensitivity() {
    let plain_prose = "1、说说项目的整体流程\n\t5、主体识别    切分完成的chunk我们可以根据部分chunk让大模型帮我们识别主体名称并且保存到milvus，为了后期的检索";

    // 1. Untagged and plain-text blocks with normal prose / indented notes must soft-wrap (return true)
    assert!(
        should_wrap_code_block(None, plain_prose),
        "None (no language specified) with prose must soft-wrap"
    );
    assert!(
        should_wrap_code_block(Some(""), plain_prose),
        "Empty string language with prose must soft-wrap"
    );
    assert!(
        should_wrap_code_block(Some("   "), plain_prose),
        "Whitespace-only language with prose must soft-wrap"
    );
    for lang in [
        "text",
        "TEXT",
        "Text",
        "  text  ",
        "  TEXT  ",
        "txt",
        "plain",
        "plaintext",
    ] {
        assert!(
            should_wrap_code_block(Some(lang), plain_prose),
            "'{lang}' language with prose must soft-wrap"
        );
    }

    // 2. Untagged and 'text' blocks containing fixed-layout trees/boxes/tables must retain horizontal scroll (return false)
    let unicode_tree = "src/\n├── main.rs\n│   └── lib.rs\n└── utils.rs";
    let unicode_box = "┌─────┐\n│ App │\n└─────┘";
    let ascii_tree = "root/\n|-- src/\n|   `-- main.rs\n+-- Cargo.toml";
    let ascii_box = "+---+---+\n| a | b |\n+---+---+";
    for diagram in [unicode_tree, unicode_box, ascii_tree, ascii_box] {
        assert!(
            !should_wrap_code_block(None, diagram),
            "Untagged fixed-layout diagram must NOT wrap:\n{diagram}"
        );
        assert!(
            !should_wrap_code_block(Some("text"), diagram),
            "'text' fixed-layout diagram must NOT wrap:\n{diagram}"
        );
    }

    // 3. Plain prose with horizontal dividers or a single inline pipe must still soft-wrap (return true)
    assert!(
        should_wrap_code_block(None, "标题\n─────\n正文"),
        "Prose with horizontal box-drawing divider must soft-wrap"
    );
    assert!(
        should_wrap_code_block(Some("text"), "命令 a | b 很长一段说明"),
        "Prose with a single inline pipe must soft-wrap"
    );

    // 4. Explicit diagram tags ('ascii', 'tree') must retain horizontal scroll (return false)
    for lang in ["ascii", "ASCII", "tree", "  tree  "] {
        assert!(
            !should_wrap_code_block(Some(lang), plain_prose),
            "Explicit '{lang}' tag must NOT wrap"
        );
    }

    // 5. Programming languages must soft-wrap (return true), even with box-drawing characters in comments
    for lang in ["python", "rust", "javascript", "  python  ", "Python"] {
        assert!(
            should_wrap_code_block(Some(lang), plain_prose),
            "'{lang}' language must soft-wrap"
        );
        assert!(
            should_wrap_code_block(Some(lang), unicode_tree),
            "'{lang}' language with box-drawing comments must still soft-wrap"
        );
    }
}


/// Phase G P2-c: Unit tests for format_mtime pure function
#[test]
fn test_format_mtime_none_epoch_pre_epoch_and_future_fallbacks() {
    let now = SystemTime::now();

    // 1. None mtime -> returns None
    assert_eq!(
        format_mtime(None, now),
        None,
        "format_mtime(None, now) must return None"
    );

    // 2. Pre-epoch fallback (e.g. 100 seconds before UNIX_EPOCH) -> returns None
    let pre_epoch = UNIX_EPOCH
        .checked_sub(Duration::from_secs(100))
        .unwrap_or(UNIX_EPOCH);
    // On systems where checked_sub succeeds, it must return None
    if pre_epoch < UNIX_EPOCH {
        assert_eq!(
            format_mtime(Some(pre_epoch), now),
            None,
            "Pre-epoch timestamp must return None fallback"
        );
    }

    // 3. Unix epoch -> valid format (1970/01/01 ...)
    let epoch_str = format_mtime(Some(UNIX_EPOCH), now).expect("epoch must format");
    assert_eq!(epoch_str.len(), 16);
    assert!(epoch_str.starts_with("1970/01/01"));

    // 4. Normal current time -> valid format YYYY/MM/DD HH:mm
    let now_str = format_mtime(Some(now), now).expect("now must format");
    assert_eq!(now_str.len(), 16);
    assert_eq!(&now_str[4..5], "/");
    assert_eq!(&now_str[7..8], "/");
    assert_eq!(&now_str[10..11], " ");
    assert_eq!(&now_str[13..14], ":");

    // 5. Future time (e.g. 1 hour in future) -> clamped to `now`
    let future = now + Duration::from_secs(3600);
    let future_str = format_mtime(Some(future), now).expect("future time must format gracefully");
    assert_eq!(
        future_str, now_str,
        "Future timestamp must clamp to now to avoid confusing clock skew displays"
    );
}
