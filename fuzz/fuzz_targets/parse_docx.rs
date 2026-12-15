#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    jz_office_fuzz::parse_package_bytes(data);
});
