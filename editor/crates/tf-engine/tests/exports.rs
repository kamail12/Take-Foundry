// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

mod common;
use common::*;
use serde_json::json;
use tf_engine::Caller;

#[test]
fn exports_run_in_the_background_and_record_their_origin() {
    let d = Desk::with_cut();
    let source = std::fs::read(&footage().0).unwrap();
    let job = d.agent("export_start", json!({ "name": "../../sneaky name", "start": "30f", "end": "90f", "resolution": 360 }));
    let id = job["id"].as_str().unwrap();
    // Editing goes on while the export uses its own snapshot.
    let exported = d.revision();
    d.user("clip_trim", json!({ "clipId": "c8", "end": "40f", "expectedRevision": exported }));
    let r = (0..5).map(|_| d.agent("export_status", json!({ "id": id, "wait": 30 }))).find(|r| r["state"] != "running").expect("the export ends");
    assert_eq!(r["state"], json!("done"), "{r}");
    assert_eq!((&r["report"]["frames"], &r["report"]["width"], &r["report"]["height"], &r["revision"]), (&json!(60), &json!(640), &json!(360), &json!(exported)));
    let file = std::path::PathBuf::from(r["report"]["file"].as_str().unwrap());
    assert_eq!(file.parent().unwrap(), d.project().join("exports"));
    assert!(std::fs::read_to_string(d.project().join("exports/index.jsonl")).unwrap().contains(&format!("\"revision\":{exported}")));
    // The same name again gets a new file.
    let again = d.agent("export_start", json!({ "name": "../../sneaky name", "start": "0f", "end": "10f", "resolution": 360 }));
    assert_ne!(again["file"], r["file"]);
    let draft = d.agent("render_range", json!({ "start": "0f", "end": "15f" }));
    let r = (0..5).map(|_| d.agent("export_status", json!({ "id": draft["id"], "wait": 30 }))).find(|r| r["state"] != "running").expect("the export ends");
    assert_eq!((&r["state"], &r["report"]["height"]), (&json!("done"), &json!(540)));
    assert_eq!(std::fs::read(&footage().0).unwrap(), source, "footage is never touched");
    let onto = d.refused(Caller::User, "export_start", json!({ "path": footage().0, "overwrite": true }));
    assert_eq!(onto.code, "not_allowed");
}

#[test]
fn a_cancelled_export_leaves_no_file() {
    let d = Desk::with_cut();
    let a = d.user("export_start", json!({ "name": "long" }));
    let b = d.user("export_start", json!({ "name": "waiting" }));
    d.user("export_cancel", json!({ "id": b["id"] }));
    d.user("export_cancel", json!({ "id": a["id"] }));
    for id in [&a["id"], &b["id"]] {
        assert_eq!(d.user("export_status", json!({ "id": id, "wait": 20 }))["state"], json!("cancelled"));
    }
    let left: Vec<_> = std::fs::read_dir(d.project().join("exports")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(left.is_empty(), "{left:?}");
    let e = d.refused(Caller::User, "export_start", json!({ "start": "5000f" }));
    assert_eq!(e.code, "empty_range");
}

fn finished(d: &Desk, args: serde_json::Value) -> serde_json::Value {
    let job = d.agent("export_start", args);
    (0..5).map(|_| d.agent("export_status", json!({ "id": job["id"], "wait": 30 }))).find(|r| r["state"] != "running" && r["state"] != "queued").expect("the export ends")
}

#[test]
fn one_cut_leaves_in_any_shape_size_rate_and_codec() {
    let d = Desk::with_cut();
    let before = d.session().project();
    let cases = [
        (json!({ "start": "0f", "end": "30f", "shape": "9:16", "resolution": 1080, "fps": 60 }), (1080, 1920, 60, "H.264", "mp4")),
        (json!({ "start": "0f", "end": "15f", "resolution": 2160, "codec": "hevc" }), (3840, 2160, 15, "HEVC", "mp4")),
        (json!({ "start": "0f", "end": "15f", "shape": "1:1", "fit": "contain", "codec": "proRes422", "fps": 24 }), (720, 720, 12, "ProRes 422", "mov")),
        (json!({ "start": "0f", "end": "15f", "resolution": 480, "fps": 120, "bitrate": 5 }), (854, 480, 60, "H.264", "mp4")),
    ];
    for (args, (w, h, frames, codec, ext)) in cases {
        let r = finished(&d, args.clone());
        let got = &r["report"];
        assert_eq!((&r["state"], &got["width"], &got["height"], &got["frames"], &got["codec"]), (&json!("done"), &json!(w), &json!(h), &json!(frames), &json!(codec)), "{args} {r}");
        assert!(got["file"].as_str().unwrap().ends_with(ext));
    }
    assert!(*before == *d.session().project(), "another shape does not touch the project");
    for (args, code) in [(json!({ "shape": "wide" }), "invalid_argument"), (json!({ "resolution": 9000 }), "invalid_argument"), (json!({ "fps": 27.13 }), "invalid_argument"), (json!({ "bitrate": 0 }), "invalid_argument")] {
        assert_eq!(d.refused(Caller::Agent, "export_start", args).code, code);
    }
    let cover = d.agent("frame_save", json!({ "at": "45f", "name": "cover" }));
    let png = std::fs::read(cover["file"].as_str().unwrap()).unwrap();
    assert_eq!((&png[1..4], u32::from_be_bytes(png[16..20].try_into().unwrap())), (&b"PNG"[..], 1280));
}

#[test]
fn waiting_without_an_id_waits_for_every_export() {
    let d = Desk::with_cut();
    for name in ["one", "two"] {
        d.agent("export_start", json!({ "name": name, "start": "0f", "end": "30f", "resolution": 360 }));
    }
    let r = d.agent("export_status", json!({ "wait": 30 }));
    let states: Vec<_> = r["exports"].as_array().unwrap().iter().map(|e| e["state"].as_str().unwrap()).collect();
    assert_eq!((states, &r["earlier"]), (vec!["done", "done"], &json!([])), "{r}");
}

#[test]
fn a_later_session_learns_how_exports_ended() {
    let d = Desk::with_cut();
    let kept = finished(&d, json!({ "name": "kept", "start": "0f", "end": "10f", "resolution": 360 }));
    let gone = finished(&d, json!({ "name": "gone", "start": "0f", "end": "10f", "resolution": 360 }));
    // Somebody puts a file in the way while the export waits behind another one.
    let first = d.agent("export_start", json!({ "name": "first", "resolution": 2160 }));
    let failed = d.agent("export_start", json!({ "name": "blocked", "start": "0f", "end": "10f", "resolution": 360 }));
    std::fs::write(failed["file"].as_str().unwrap(), "mine").unwrap();
    d.agent("export_cancel", json!({ "id": first["id"] }));
    assert_eq!(d.agent("export_status", json!({ "id": failed["id"], "wait": 30 }))["state"], json!("failed"));
    std::fs::remove_file(gone["file"].as_str().unwrap()).unwrap();
    let dir = d.project();
    d.user("host_close", json!({}));
    d.user("host_open", json!({ "path": dir }));
    let r = d.agent("export_status", json!({}));
    let earlier = r["earlier"].as_array().unwrap();
    assert_eq!(earlier.len(), 2, "cancelled exports and removed files are left out: {r}");
    assert_eq!((&earlier[0]["state"], &earlier[0]["error"]["code"], &earlier[0]["file"]), (&json!("failed"), &json!("file_exists"), &failed["file"]));
    assert_eq!((&earlier[1]["state"], &earlier[1]["file"]), (&json!("done"), &kept["file"]));
    let e = d.refused(Caller::Agent, "export_status", json!({ "id": kept["id"] }));
    assert!(e.code == "not_found" && e.message.contains("without an id"), "{}", e.message);
}

#[test]
fn a_finished_film_is_made_to_fit() {
    let d = Desk::with_cut();
    let big = finished(&d, json!({ "name": "big", "codec": "hevc", "bitrate": 30 }));
    let bytes = big["report"]["bytes"].as_u64().unwrap();
    // It fits already: nothing is made.
    let r = d.agent("film_compress", json!({ "file": "big.mp4", "for": "mail" }));
    assert_eq!((&r["state"], &r["bytes"], &r["file"]), (&json!("fits"), &json!(bytes), &big["file"]), "{r}");
    let mb = (bytes / 2) as f64 / 1e6;
    let job = d.agent("film_compress", json!({ "file": "big.mp4", "maxMb": mb, "name": "small" }));
    assert_eq!((&job["from"], &job["revision"], &job["limit"]), (&big["file"], &json!(null), &json!(bytes / 2)), "{job}");
    let r = d.agent("export_status", json!({ "id": job["id"], "wait": 30 }));
    let made = &r["report"];
    assert_eq!((&r["state"], &made["width"], &made["height"], &made["fps"], &made["frames"], &made["codec"]), (&json!("done"), &json!(1280), &json!(720), &json!(30.0), &json!(240), &json!("HEVC")), "size, rate and codec stay: {r}");
    assert!(made["bytes"].as_u64().unwrap() <= bytes / 2 && made["likeness"]["ssim"].as_f64().unwrap() > 0.9, "{r}");
    assert!(std::fs::read_to_string(d.project().join("exports/index.jsonl")).unwrap().lines().last().unwrap().contains("\"from\":"));
    // Without a file it is the cut itself.
    let job = d.agent("film_compress", json!({ "for": "x", "start": "0f", "end": "30f" }));
    assert!(job["file"].as_str().unwrap().ends_with("Test Main for x.mp4") && job["revision"].is_u64(), "{job}");
    assert_eq!(d.agent("export_status", json!({ "id": job["id"], "wait": 30 }))["state"], json!("done"));
    let plan = d.agent("export_plan", json!({ "maxMb": 0.1 }));
    assert_eq!(plan["limit"], json!(100_000));
    assert!(plan["warnings"][0].as_str().unwrap().contains("codec hevc"), "{plan}");
    for (args, code) in [
        (json!({ "file": "big.mp4" }), "invalid_argument"),
        (json!({ "maxMb": 5, "codec": "proRes422" }), "invalid_argument"),
        (json!({ "maxMb": 5, "file": "nothing.mp4" }), "not_found"),
        (json!({ "maxMb": 5, "file": footage().0 }), "not_allowed"),
    ] {
        assert_eq!(d.refused(Caller::Agent, "film_compress", args.clone()).code, code, "{args}");
    }
    // An asset was let in by the person, wherever it lies.
    assert_eq!(d.agent("film_compress", json!({ "maxMb": 500, "file": "a6" }))["state"], json!("fits"));
}

#[test]
fn an_agent_watches_a_film_page_by_page() {
    let d = Desk::with_cut();
    let picture = |args: serde_json::Value| {
        let r = tf_engine::dispatch(&d.host, Caller::Agent, "preview_frame", args).unwrap();
        let file = d.dir.path().join("picture.jpg");
        std::fs::write(&file, r.image.unwrap()).unwrap();
        let (w, h, _) = tf_media::os::still_size(&file).unwrap();
        (r.value, (w, h))
    };
    let (v, (w, h)) = picture(json!({ "every": "1s", "count": 5 }));
    assert_eq!((&v["frames"], &v["next"]), (&json!(["0f", "30f", "60f", "90f", "120f"]), &json!("150f")), "{v}");
    assert!(w.max(h) <= 1536 && w.max(h) > 1400, "{w}x{h}");
    let (v, _) = picture(json!({ "every": "1s", "start": v["next"], "count": 5 }));
    assert_eq!((&v["frames"], &v["next"]), (&json!(["150f", "180f", "210f"]), &json!(null)));
    let (v, _) = picture(json!({ "start": "0f", "end": "100f", "count": 3 }));
    assert_eq!(v["frames"], json!(["0f", "49f", "99f"]));
    finished(&d, json!({ "name": "film", "resolution": 360 }));
    let (v, _) = picture(json!({ "file": "film.mp4" }));
    assert_eq!((&v["of"], &v["size"], v["frames"].as_array().unwrap().len()), (&json!(240), &json!("640x360"), 12), "{v}");
    let (v, size) = picture(json!({ "file": "film.mp4", "at": "100f" }));
    assert_eq!((&v["frames"], size), (&json!(["100f"]), (640, 360)));
    for (args, code) in [(json!({ "every": "0f" }), "invalid_argument"), (json!({ "every": "1s", "start": "900f" }), "invalid_argument"), (json!({ "file": footage().0 }), "not_allowed")] {
        assert_eq!(d.refused(Caller::Agent, "preview_frame", args).code, code);
    }
}
