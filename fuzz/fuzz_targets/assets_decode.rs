#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = aiv_assets::validate_image(data);
    let _ = aiv_assets::svg(data);
    let _ = aiv_assets::still_image(data.to_vec());
    if let Ok((_, duration)) = aiv_assets::footage::inspect(data) {
        let _ = aiv_assets::footage::frame(data, 0);
        if duration > 0 {
            let _ = aiv_assets::footage::frame(data, duration - 1);
        }
    }
});
