//! The resize ledger's JSON lines, which `specular-bench resize-report`
//! reads, byte for byte. Times are zeroed, since they are the clock's, once
//! each is seen to be a whole number of microseconds.

use specular_core::ledger::{self, Entry, PageDrawn, PaintFacts};
use specular_core::{CssSize, PixelSize};

fn entries() -> Vec<Entry> {
    let page = PageDrawn {
        page: 3,
        wanted: CssSize::new(800, 500),
        drawn: CssSize::new(790, 500),
        texels: PixelSize::new(1580, 1000),
    };
    vec![
        Entry::LiveBegin,
        Entry::LiveEnd,
        Entry::WinSize(1400.0, 900.5),
        Entry::Slot(1400.0, 836.0),
        Entry::Ask {
            page: 3,
            seq: 7,
            css: CssSize::new(800, 500),
            scale: 2.0,
            why: "viewport",
        },
        Entry::ViewRect(3, CssSize::new(800, 500)),
        Entry::Paint(PaintFacts {
            page: 3,
            coded: PixelSize::new(1600, 1000),
            matches: true,
            content: [0, 0, 1600, 1000],
            source: (1600, 1000, true),
            counter: (42, false),
            timestamp: 123_456,
        }),
        Entry::PaintDropped(3),
        Entry::Pump {
            dur_us: 120,
            short: 4,
        },
        Entry::Tick,
        Entry::Frame {
            dur_us: 9000,
            surface: PixelSize::new(2800, 1800),
            reconfigured: true,
            acquire_us: 300,
            pages: [page, page, PageDrawn::default(), PageDrawn::default()],
            page_count: 2,
        },
        Entry::Import(3, 250),
        Entry::Loop(1700),
        Entry::Step(5),
    ]
}

/// `text` with every line's leading `"t":<n>` written as `"t":0`, each
/// line kept as written, its newline included. A time that is not one or
/// more ASCII digits, as the resize report reads it into a `u64`, is an
/// error.
fn zero_times(text: &str) -> Result<String, String> {
    (text.split_inclusive('\n'))
        .map(|line| {
            let (time, rest) = (line.strip_prefix(r#"{"t":"#))
                .and_then(|rest| rest.split_once(','))
                .ok_or_else(|| format!("no leading time: {line:?}"))?;
            let digits = !time.is_empty() && time.bytes().all(|byte| byte.is_ascii_digit());
            if !digits || time.parse::<u64>().is_err() {
                return Err(format!("the time is not a u64: {line:?}"));
            }
            Ok(format!(r#"{{"t":0,{rest}"#))
        })
        .collect()
}

#[test]
fn the_ledger_writes_one_json_line_an_entry() {
    assert_eq!(ledger::text(), None, "off until started");
    ledger::start();
    for entry in entries() {
        ledger::record(entry);
    }
    let text = ledger::text().expect("the ledger is on");
    let expected = concat!(
        r#"{"t":0,"e":"live.begin"}"#,
        "\n",
        r#"{"t":0,"e":"live.end"}"#,
        "\n",
        r#"{"t":0,"e":"win.size","w":1400,"h":900.5}"#,
        "\n",
        r#"{"t":0,"e":"slot","w":1400,"h":836}"#,
        "\n",
        r#"{"t":0,"e":"ask","page":3,"seq":7,"w":800,"h":500,"scale":2,"why":"viewport"}"#,
        "\n",
        r#"{"t":0,"e":"cef.view_rect","page":3,"w":800,"h":500}"#,
        "\n",
        r#"{"t":0,"e":"cef.paint","page":3,"w":1600,"h":1000,"matches":true,"content_rect":[0, 0, 1600, 1000],"source_size":[1600,1000],"has_source_size":true,"capture_counter":42,"has_capture_counter":false,"timestamp":123456}"#,
        "\n",
        r#"{"t":0,"e":"cef.drop","page":3}"#,
        "\n",
        r#"{"t":0,"e":"pump","dur":120,"short":4}"#,
        "\n",
        r#"{"t":0,"e":"tick"}"#,
        "\n",
        r#"{"t":0,"e":"frame","dur":9000,"sw":2800,"sh":1800,"reconfigured":true,"acquire":300,"page_count":2,"pages":[{"page":3,"want":[800,500],"drawn":[790,500],"texels":[1580,1000]},{"page":3,"want":[800,500],"drawn":[790,500],"texels":[1580,1000]}]}"#,
        "\n",
        r#"{"t":0,"e":"import","page":3,"dur":250}"#,
        "\n",
        r#"{"t":0,"e":"loop","busy":1700}"#,
        "\n",
        r#"{"t":0,"e":"step","n":5}"#,
        "\n",
    );
    assert_eq!(zero_times(&text), Ok(expected.to_owned()));
}
