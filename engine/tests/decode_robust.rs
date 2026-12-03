// Damaged or hostile sound files must fail one key, never take the app down.

use engine::decode_file;

fn wav(rate: u32, frames: u32) -> Vec<u8> {
    let data = frames * 4;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&2u16.to_le_bytes()); // stereo
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames * 2 {
        b.extend_from_slice(&((i as i16).wrapping_mul(97)).to_le_bytes());
    }
    b
}

fn decode_bytes(name: &str, bytes: &[u8]) -> Result<engine::Sample, String> {
    let dir = std::env::temp_dir().join(format!("ssc-decode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let result = decode_file(&path, 48_000);
    let _ = std::fs::remove_file(&path);
    result
}

#[test]
fn a_valid_wav_decodes() {
    assert!(decode_bytes("ok.wav", &wav(44_100, 4410)).is_ok());
}

#[test]
fn absurd_sample_rates_are_refused_quickly() {
    // A header claiming 1 Hz would make the resampler reserve 48000x the input.
    assert!(decode_bytes("sr1.wav", &wav(1, 4410)).is_err());
}

#[test]
fn truncated_and_corrupted_files_return_instead_of_crashing() {
    let good = wav(44_100, 2000);
    let mut seed = 0x2545_f491_u32;
    for case in 0..300 {
        let mut bytes = good.clone();
        if case % 2 == 0 {
            bytes.truncate(good.len() * (case % 64 + 1) / 65);
        }
        for _ in 0..(case % 16 + 1) {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let i = seed as usize % bytes.len().max(1);
            if let Some(b) = bytes.get_mut(i) {
                *b = (seed >> 8) as u8;
            }
        }
        let _ = decode_bytes(&format!("c{case}.wav"), &bytes);
    }
}
