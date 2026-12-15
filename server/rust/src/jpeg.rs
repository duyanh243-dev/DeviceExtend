//! Mã hoá JPEG (cv2.imencode). Tách riêng để dễ đổi thư viện (ví dụ turbojpeg) nếu cần nhanh hơn.

/// Ghi `[u32 LE độ dài][dữ liệu JPEG]` vào `out` (xoá nội dung cũ). `bgra` tight w*h*4.
pub fn encode_framed(bgra: &[u8], w: usize, h: usize, quality: u8, out: &mut Vec<u8>) -> Result<(), String> {
    out.clear();
    out.extend_from_slice(&[0, 0, 0, 0]);
    let enc = jpeg_encoder::Encoder::new(&mut *out, quality);
    enc.encode(bgra, w as u16, h as u16, jpeg_encoder::ColorType::Bgra)
        .map_err(|e| e.to_string())?;
    let len = (out.len() - 4) as u32;
    out[..4].copy_from_slice(&len.to_le_bytes());
    Ok(())
}
