#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Write;

fuzz_target!(|data: &[u8]| {
    let Ok(mut tmp) = tempfile::NamedTempFile::new() else {
        return;
    };
    if tmp.write_all(data).is_err() {
        return;
    }
    if let Ok(mut doc) = aiv_container::Document::open(tmp.path()) {
        let ids: Vec<String> = doc.entries().iter().map(|e| e.id.clone()).collect();
        for id in ids {
            let _ = doc.read(&id);
        }
    }
    let _ = aiv_compiler::check(tmp.path(), false);
});
