use super::*;
use crate::look::Look;

#[test]
fn stored_near_minimum_ranges_round_trip() {
    for i in 0..2000 {
        let hz = 20.0 + i as f32 * 9.713;
        let db = -126.0 + i as f32 * 0.05;
        for offset in [-0.0001_f32, 0.0, 0.0001] {
            let high = hz * 1.01 + offset;
            let top = db + 1.0 + offset;
            let mut look = Look::default();
            if valid_hz_span(hz as _, high as _) {
                (look.vis.lo_hz, look.vis.hi_hz) = (hz, high);
            }
            if valid_db_span(db as _, top as _) {
                (look.vis.floor_db, look.vis.top_db) = (db, top);
                (look.vis.spec_floor_db, look.vis.spec_top_db) = (db, top);
            }
            assert_eq!(
                Look::parse(&look.to_text()).vis,
                look.vis,
                "{hz} {high} {db} {top}"
            );
        }
    }
    let rejected =
        Look::parse("mdplay-look 1\nvis-hz 1000.002..1010.00202\nvis-db -64.000003..-63.000003\n");
    assert_eq!(rejected.vis, VisSettings::default());
}

#[test]
fn exact_decimal_minimum_spans_survive_look_loading() {
    let look =
        Look::parse("mdplay-look 1\nvis-hz 30..30.3\nvis-db -1.3..-0.3\nvis-spec-db -1.3..-0.3\n");
    assert_eq!((look.vis.lo_hz, look.vis.hi_hz), (30.0, 30.3));
    assert_eq!((look.vis.floor_db, look.vis.top_db), (-1.3, -0.3));
    assert_eq!((look.vis.spec_floor_db, look.vis.spec_top_db), (-1.3, -0.3));
    let bad = Look::parse("mdplay-look 1\nvis-hz 30..30.2999\nvis-db -1.3..-0.3001\n");
    assert_eq!(bad.vis, VisSettings::default());
}

#[test]
fn ranges_below_binary_exact_minimum_spans_are_rejected_on_load() {
    let l = Look::parse(
        "mdplay-look 1\nvis-hz 999.99994..1000.00006\nvis-db -1e-40..0\nvis-spec-db -1e-40..0\n",
    );
    assert_eq!(l.vis, VisSettings::default());
    let l = Look::parse("mdplay-look 1\nvis-hz 1000..1010\nvis-db -1..0\nvis-spec-db -1..0\n");
    assert_eq!((l.vis.lo_hz, l.vis.hi_hz), (1000.0, 1010.0));
    assert_eq!((l.vis.floor_db, l.vis.top_db), (-1.0, 0.0));
    assert_eq!((l.vis.spec_floor_db, l.vis.spec_top_db), (-1.0, 0.0));
    let l = Look::parse("mdplay-look 1\nvis-hz 1000..1009.999\n");
    assert_eq!(l.vis, VisSettings::default());
}

#[test]
fn old_spectrogram_ranges_are_bounded_to_the_signal_encoding() {
    let v = Look::parse("mdplay-look 1\nvis-spec-db -140..-20\n").vis;
    assert_eq!((v.spec_floor_db, v.spec_top_db), (-127.0, -20.0));
    let v = Look::parse("mdplay-look 1\nvis-spec-db -140..-130\n").vis;
    assert_eq!(v, VisSettings::default());
}

#[test]
fn the_defaults_write_nothing_and_every_setting_goes_round_the_looks_text() {
    let mut pairs = Vec::new();
    VisSettings::default().write(&mut pairs);
    assert!(pairs.is_empty(), "{pairs:?}");
    let mut look = Look::default();
    let v = &mut look.vis;
    v.mode = Mode::Spectrogram;
    v.column = Column::Peaks;
    v.source = VisSource::BeforeDsp;
    v.bars = 80;
    v.lo_hz = 20.0;
    v.hi_hz = 20_000.0;
    v.floor_db = -80.0;
    v.top_db = -6.0;
    v.fft = 16384;
    v.channel = Channel::Side;
    v.tilt = 4.5;
    v.motion.rise = 0.4;
    v.motion.fall = 2.0;
    v.motion.hold = 0.25;
    v.motion.cap_fall = 1.0;
    v.caps = false;
    v.grid = true;
    v.labels = false;
    v.hover = false;
    v.palette = Palette::Spek;
    v.spec_floor_db = -120.0;
    v.spec_top_db = -40.0;
    v.gamma = 1.5;
    v.px_per_s = 120;
    v.badge = Badge::PsrTp;
    v.target = Some(-14.0);
    v.rate_cap = RateCap::Sixty;
    v.analyses = 100;
    let text = look.to_text();
    assert!(text.contains("vis-mode spectrogram"), "{text}");
    assert_eq!(Look::parse(&text).vis, look.vis);
}

#[test]
fn a_value_out_of_reason_keeps_the_default_and_an_unknown_key_is_kept_for_later() {
    let text = "mdplay-look 1\nvis-bars 4000\nvis-hz 900..100\nvis-fft 3000\nvis-target loud\nvis-db -10..-80\nvis-palette plaid\nvis-future 1\n";
    let look = Look::parse(text);
    assert_eq!(look.vis, VisSettings::default());
    assert!(
        look.to_text().contains("vis-future 1"),
        "{}",
        look.to_text()
    );
    let look = Look::parse("mdplay-look 1\nvis-target none\nvis-target -23\n");
    assert_eq!(look.vis.target, Some(-23.0));
}
