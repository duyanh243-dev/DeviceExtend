//! Xử lý ảnh: co ảnh (cv2.resize), vẽ con trỏ chuột, BGRA -> I420 (cv2.cvtColor).
//! Không phụ thuộc crate ngoài; chia việc theo hàng cho nhiều luồng.
use crate::monitors::DispRect;

/// Ảnh BGRA (byte 3 là alpha/không dùng), mỗi hàng `stride` byte.
pub struct Img<'a> {
    pub data: &'a [u8],
    pub w: usize,
    pub h: usize,
    pub stride: usize,
}

/// Số luồng logic của máy.
pub fn cpu_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).max(1)
}

/// Luồng cho bộ co ảnh + đổi màu. `scale_threads = 0` (Auto) = số luồng CPU, tối đa 4 (như bản trước).
/// Đặt số cụ thể thì lấy đúng số đó, tối đa bằng số luồng CPU.
pub fn threads() -> usize {
    let cfg = crate::config::get().num("rust", "scale_threads", 0usize);
    auto_or(cfg, cpu_threads())
}

fn auto_or(cfg: usize, cpu: usize) -> usize {
    if cfg > 0 {
        return cfg.min(cpu);
    }
    cpu.clamp(1, 4)
}

/// `[h264_server] ffmpeg_threads` > 0: ép `-threads` cho libx264. 0 (mặc định) = để ffmpeg/x264 tự chọn (không truyền cờ).
pub fn ffmpeg_threads() -> Option<usize> {
    let n = crate::config::get().num("h264_server", "ffmpeg_threads", 0usize);
    if n > 0 {
        Some(n)
    } else {
        None
    }
}

#[cfg(test)]
mod thread_tests {
    use super::*;
    #[test]
    fn scaler_threads() {
        assert_eq!(auto_or(0, 1), 1);
        assert_eq!(auto_or(0, 4), 4);
        assert_eq!(auto_or(0, 12), 4);
        assert_eq!(auto_or(6, 4), 4); // không vượt số luồng CPU
        assert_eq!(auto_or(6, 12), 6); // chọn tay được cao hơn 4
    }
}

/// Chia `dst` thành các khối gồm nhiều hàng liên tiếp, mỗi khối một luồng.
/// `f(hàng_đầu, khối)`.
fn par_rows<F>(dst: &mut [u8], row_bytes: usize, rows: usize, nthreads: usize, f: F)
where
    F: Fn(usize, &mut [u8]) + Sync,
{
    if nthreads <= 1 || rows < 16 || rows * row_bytes < 64 * 1024 {
        f(0, dst);
        return;
    }
    let per = (rows + nthreads - 1) / nthreads;
    std::thread::scope(|s| {
        for (i, chunk) in dst.chunks_mut(per * row_bytes).enumerate() {
            let f = &f;
            s.spawn(move || f(i * per, chunk));
        }
    });
}

fn copy_same_size(src: &Img, dst: &mut [u8]) {
    let rb = src.w * 4;
    for y in 0..src.h {
        dst[y * rb..(y + 1) * rb].copy_from_slice(&src.data[y * src.stride..y * src.stride + rb]);
    }
}

/// INTER_NEAREST (luồng MJPEG). `dst` = BGRA dw*dh*4.
pub fn scale_nearest(src: &Img, dw: usize, dh: usize, dst: &mut Vec<u8>) {
    dst.resize(dw * dh * 4, 0);
    if src.w == dw && src.h == dh {
        copy_same_size(src, dst);
        return;
    }
    let xmap: Vec<usize> = (0..dw).map(|x| (x * src.w / dw).min(src.w - 1) * 4).collect();
    par_rows(dst, dw * 4, dh, threads(), |y0, chunk| {
        for (r, row) in chunk.chunks_mut(dw * 4).enumerate() {
            let sy = ((y0 + r) * src.h / dh).min(src.h - 1);
            let srow = &src.data[sy * src.stride..];
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let o = xmap[x];
                px.copy_from_slice(&srow[o..o + 4]);
            }
        }
    });
}

/// Trọng số co ảnh theo diện tích đúng như INTER_AREA của OpenCV: mỗi điểm đích là trung bình có
/// trọng số của các điểm nguồn mà nó phủ lên (điểm nguồn ở rìa chỉ được tính phần bị phủ).
/// Trọng số cố định 16 bit, tổng mỗi điểm đích = 65536.
struct Taps {
    start: Vec<usize>,
    off: Vec<usize>,
    w: Vec<u32>,
}

fn taps(sn: usize, dn: usize) -> Taps {
    let mut t = Taps { start: Vec::with_capacity(dn), off: Vec::with_capacity(dn + 1), w: Vec::new() };
    for i in 0..dn {
        // đơn vị 1/dn điểm nguồn: điểm đích i phủ [i*sn, (i+1)*sn)
        let (lo, hi) = (i * sn, (i + 1) * sn);
        let (k0, k1) = (lo / dn, (hi + dn - 1) / dn);
        t.start.push(k0);
        t.off.push(t.w.len());
        let n = k1 - k0;
        let mut sum = 0u32;
        for (j, k) in (k0..k1).enumerate() {
            let a = (k * dn).max(lo);
            let b = ((k + 1) * dn).min(hi);
            let w = if j + 1 == n { 65536 - sum } else { ((b - a) as u64 * 65536 / sn as u64) as u32 };
            sum += w;
            t.w.push(w);
        }
    }
    t.off.push(t.w.len());
    t
}

/// Lọc ngang một hàng nguồn -> `out` (3 kênh B,G,R mỗi điểm đích, thang 2^16)
fn horiz(row: &[u8], xt: &Taps, out: &mut [u32]) {
    for dx in 0..xt.start.len() {
        let (mut b, mut g, mut r) = (0u32, 0u32, 0u32);
        for (j, &w) in xt.w[xt.off[dx]..xt.off[dx + 1]].iter().enumerate() {
            let o = (xt.start[dx] + j) * 4;
            b += row[o] as u32 * w;
            g += row[o + 1] as u32 * w;
            r += row[o + 2] as u32 * w;
        }
        out[dx * 3] = b;
        out[dx * 3 + 1] = g;
        out[dx * 3 + 2] = r;
    }
}

/// INTER_AREA (luồng H.264). `dst` = BGRA dw*dh*4.
pub fn scale_area(src: &Img, dw: usize, dh: usize, dst: &mut Vec<u8>) {
    dst.resize(dw * dh * 4, 0);
    if src.w == dw && src.h == dh {
        copy_same_size(src, dst);
        return;
    }
    let xt = taps(src.w, dw);
    let yt = taps(src.h, dh);
    par_rows(dst, dw * 4, dh, threads(), |y0, chunk| {
        let mut cache = vec![0u32; dw * 3];
        let mut cache_row = usize::MAX;
        let mut acc = vec![0u64; dw * 3];
        for (r, row) in chunk.chunks_mut(dw * 4).enumerate() {
            let y = y0 + r;
            acc.iter_mut().for_each(|v| *v = 0);
            for (j, &wy) in yt.w[yt.off[y]..yt.off[y + 1]].iter().enumerate() {
                let sy = yt.start[y] + j;
                if sy != cache_row {
                    horiz(&src.data[sy * src.stride..sy * src.stride + src.w * 4], &xt, &mut cache);
                    cache_row = sy; // hàng rìa dùng chung cho hai hàng đích liền nhau
                }
                for (a, &c) in acc.iter_mut().zip(cache.iter()) {
                    *a += c as u64 * wy as u64;
                }
            }
            for (dx, px) in row.chunks_exact_mut(4).enumerate() {
                for c in 0..3 {
                    px[c] = ((acc[dx * 3 + c] + (1u64 << 31)) >> 32).min(255) as u8;
                }
                px[3] = 255;
            }
        }
    });
}

/// Xoay ảnh BGRA theo chiều kim đồng hồ 90/180/270 độ. Trả về (rộng, cao) mới; `dst` tight.
pub fn rotate_bgra(src: &Img, deg: u32, dst: &mut Vec<u8>) -> (usize, usize) {
    let (w, h) = (src.w, src.h);
    let (nw, nh) = if deg == 90 || deg == 270 { (h, w) } else { (w, h) };
    dst.resize(nw * nh * 4, 0);
    const T: usize = 16;
    for ty in (0..h).step_by(T) {
        for tx in (0..w).step_by(T) {
            for y in ty..(ty + T).min(h) {
                for x in tx..(tx + T).min(w) {
                    let (nx, ny) = match deg {
                        90 => (h - 1 - y, x),
                        270 => (y, w - 1 - x),
                        180 => (w - 1 - x, h - 1 - y),
                        _ => (x, y),
                    };
                    let s = y * src.stride + x * 4;
                    let d = (ny * nw + nx) * 4;
                    dst[d..d + 4].copy_from_slice(&src.data[s..s + 4]);
                }
            }
        }
    }
    (nw, nh)
}

// ---- Con trỏ chuột (monitor_server.draw_cursor) -----------------------------------------------------
const ARROW: [(i32, i32); 7] = [(0, 0), (0, 16), (4, 12), (7, 19), (10, 18), (7, 11), (12, 11)];

fn put(frame: &mut [u8], fw: i32, fh: i32, x: i32, y: i32, c: u8) {
    if x >= 0 && y >= 0 && x < fw && y < fh {
        let o = (y as usize * fw as usize + x as usize) * 4;
        frame[o] = c;
        frame[o + 1] = c;
        frame[o + 2] = c;
    }
}

/// Vẽ mũi tên trắng viền đen vào `frame` (BGRA tight, fw x fh). (px,py) là tọa độ con trỏ trên màn hình PC.
pub fn draw_cursor(frame: &mut [u8], fw: usize, fh: usize, rect: DispRect, px: i32, py: i32, scale: f64) {
    let (left, top, right, bottom) = rect;
    if !(left <= px && px < right && top <= py && py < bottom) {
        return;
    }
    let x = (px - left) as f64 * fw as f64 / (right - left).max(1) as f64;
    let y = (py - top) as f64 * fh as f64 / (bottom - top).max(1) as f64;
    let pts: Vec<(i32, i32)> = ARROW
        .iter()
        .map(|&(dx, dy)| ((x + dx as f64 * scale).round() as i32, (y + dy as f64 * scale).round() as i32))
        .collect();
    let (fwi, fhi) = (fw as i32, fh as i32);
    // tô trắng (even-odd, quét từng dòng)
    let ymin = pts.iter().map(|p| p.1).min().unwrap().max(0);
    let ymax = pts.iter().map(|p| p.1).max().unwrap().min(fhi - 1);
    for yy in ymin..=ymax {
        let mut xs: Vec<i32> = Vec::new();
        for i in 0..pts.len() {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[(i + 1) % pts.len()];
            if (y0 <= yy && y1 > yy) || (y1 <= yy && y0 > yy) {
                xs.push(x0 + ((yy - y0) as i64 * (x1 - x0) as i64 / (y1 - y0) as i64) as i32);
            }
        }
        xs.sort_unstable();
        for pair in xs.chunks_exact(2) {
            for xx in pair[0]..=pair[1] {
                put(frame, fwi, fhi, xx, yy, 255);
            }
        }
    }
    // viền đen (Bresenham)
    for i in 0..pts.len() {
        let (mut x0, mut y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            put(frame, fwi, fhi, x0, y0, 0);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

// ---- BGRA -> I420 (BT.601, dải limited như cv2.COLOR_BGR2YUV_I420) ------------------------------------
#[inline]
fn yuv(b: i32, g: i32, r: i32) -> (u8, i32, i32) {
    let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
    let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
    let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
    (y.clamp(0, 255) as u8, u, v)
}

/// `bgra` tight w*h*4 (w, h chẵn). Kết quả: Y (w*h) + U (w*h/4) + V (w*h/4).
pub fn bgra_to_i420(bgra: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
    assert!(w % 2 == 0 && h % 2 == 0 && bgra.len() >= w * h * 4);
    out.resize(w * h * 3 / 2, 0);
    let (yp, uv) = out.split_at_mut(w * h);
    let (up, vp) = uv.split_at_mut(w * h / 4);
    let cw = w / 2;
    let pair_rows = h / 2;
    let nt = if w * h < 128 * 1024 { 1 } else { threads() };
    let per = ((pair_rows + nt - 1) / nt).max(1);
    let work = |first_pair: usize, y: &mut [u8], u: &mut [u8], v: &mut [u8]| {
        for (pr, ((yy, uu), vv)) in y
            .chunks_mut(2 * w)
            .zip(u.chunks_mut(cw))
            .zip(v.chunks_mut(cw))
            .enumerate()
        {
            let r0 = (first_pair + pr) * 2;
            let row0 = &bgra[r0 * w * 4..(r0 + 1) * w * 4];
            let row1 = &bgra[(r0 + 1) * w * 4..(r0 + 2) * w * 4];
            for cx in 0..cw {
                let (mut su, mut sv) = (0, 0);
                for (k, row) in [row0, row1].iter().enumerate() {
                    for dx in 0..2 {
                        let o = (cx * 2 + dx) * 4;
                        let (b, g, r) = (row[o] as i32, row[o + 1] as i32, row[o + 2] as i32);
                        let (yv, u, v) = yuv(b, g, r);
                        yy[k * w + cx * 2 + dx] = yv;
                        su += u;
                        sv += v;
                    }
                }
                uu[cx] = ((su + 2) >> 2).clamp(0, 255) as u8;
                vv[cx] = ((sv + 2) >> 2).clamp(0, 255) as u8;
            }
        }
    };
    if nt <= 1 {
        work(0, yp, up, vp);
        return;
    }
    std::thread::scope(|s| {
        let it = yp
            .chunks_mut(per * 2 * w)
            .zip(up.chunks_mut(per * cw))
            .zip(vp.chunks_mut(per * cw));
        for (i, ((y, u), v)) in it.enumerate() {
            let work = &work;
            s.spawn(move || work(i * per, y, u, v));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, b: u8, g: u8, r: u8) -> Vec<u8> {
        (0..w * h).flat_map(|_| [b, g, r, 255]).collect()
    }

    #[test]
    fn i420_black_white_gray() {
        let mut out = Vec::new();
        bgra_to_i420(&solid(4, 4, 255, 255, 255), 4, 4, &mut out);
        assert_eq!(out.len(), 24);
        assert!(out[..16].iter().all(|&v| v == 235));
        assert!(out[16..].iter().all(|&v| v == 128));
        bgra_to_i420(&solid(4, 4, 0, 0, 0), 4, 4, &mut out);
        assert!(out[..16].iter().all(|&v| v == 16));
    }

    #[test]
    fn i420_large_parallel_matches_single() {
        let (w, h) = (640, 480);
        let src: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        let mut a = Vec::new();
        bgra_to_i420(&src, w, h, &mut a);
        // so với tính tay một ô
        let (yv, _, _) = yuv(src[0] as i32, src[1] as i32, src[2] as i32);
        assert_eq!(a[0], yv);
        assert_eq!(a.len(), w * h * 3 / 2);
    }

    #[test]
    fn area_scaling_averages() {
        // 4x2 -> 2x1: hai ô 2x2
        let mut src = vec![0u8; 4 * 2 * 4];
        for (i, px) in src.chunks_exact_mut(4).enumerate() {
            let x = i % 4;
            let v = if x < 2 { 100 } else { 200 };
            px.copy_from_slice(&[v, v, v, 255]);
        }
        let img = Img { data: &src, w: 4, h: 2, stride: 16 };
        let mut dst = Vec::new();
        scale_area(&img, 2, 1, &mut dst);
        assert_eq!(&dst[0..3], &[100, 100, 100]);
        assert_eq!(&dst[4..7], &[200, 200, 200]);
    }

    #[test]
    fn area_scaling_non_integer_and_identity() {
        let src = solid(7, 5, 10, 20, 30);
        let img = Img { data: &src, w: 7, h: 5, stride: 28 };
        let mut dst = Vec::new();
        scale_area(&img, 3, 2, &mut dst);
        assert_eq!(dst.len(), 3 * 2 * 4);
        assert!(dst.chunks_exact(4).all(|p| p[0] == 10 && p[1] == 20 && p[2] == 30));
        scale_area(&img, 7, 5, &mut dst);
        assert_eq!(dst, src);
        scale_area(&img, 14, 10, &mut dst); // phóng to
        assert!(dst.chunks_exact(4).all(|p| p[0] == 10 && p[2] == 30));
    }

    #[test]
    fn stride_is_respected() {
        let mut src = vec![0u8; 8 * 2]; // 2x2, stride 8 -> 16 byte nhưng thêm đệm
        src.extend_from_slice(&[0u8; 0]);
        let stride = 12; // 8 byte thật + 4 byte đệm
        let mut data = vec![9u8; stride * 2];
        for y in 0..2 {
            for x in 0..2 {
                data[y * stride + x * 4..y * stride + x * 4 + 4].copy_from_slice(&[50, 60, 70, 255]);
            }
        }
        let img = Img { data: &data, w: 2, h: 2, stride };
        let mut dst = Vec::new();
        scale_area(&img, 1, 1, &mut dst);
        assert_eq!(&dst[..3], &[50, 60, 70]);
        scale_nearest(&img, 2, 2, &mut dst);
        assert_eq!(&dst[..3], &[50, 60, 70]);
    }

    #[test]
    fn cursor_draws_inside_and_clips() {
        let mut f = vec![0u8; 64 * 64 * 4];
        draw_cursor(&mut f, 64, 64, (0, 0, 64, 64), 10, 10, 1.0);
        assert!(f.chunks_exact(4).any(|p| p[0] == 255)); // có phần tô trắng
        assert!(f.chunks_exact(4).any(|p| p[3] == 0 && p[0] == 0)); // nền không bị tô hết
        let before = f.clone();
        draw_cursor(&mut f, 64, 64, (0, 0, 64, 64), 500, 500, 1.0); // ngoài màn hình
        assert_eq!(before, f);
        draw_cursor(&mut f, 64, 64, (0, 0, 64, 64), 63, 63, 1.0); // sát mép, không panic
    }

    #[test]
    fn area_scaling_is_exact_for_fractional_ratio() {
        // 3 -> 2 điểm: [0,90,180] => [(0*1+90*0.5)/1.5, (90*0.5+180*1)/1.5] = [30, 150]
        let mut src = vec![0u8; 3 * 4];
        for (i, v) in [0u8, 90, 180].iter().enumerate() {
            src[i * 4..i * 4 + 4].copy_from_slice(&[*v, *v, *v, 255]);
        }
        let img = Img { data: &src, w: 3, h: 1, stride: 12 };
        let mut dst = Vec::new();
        scale_area(&img, 2, 1, &mut dst);
        assert!((dst[0] as i32 - 30).abs() <= 1, "{}", dst[0]);
        assert!((dst[4] as i32 - 150).abs() <= 1, "{}", dst[4]);
    }

    #[test]
    fn rotation_directions() {
        // ảnh 3x2:  a b c / d e f  (mỗi chữ là một giá trị B)
        let v = [1u8, 2, 3, 4, 5, 6];
        let src: Vec<u8> = v.iter().flat_map(|&x| [x, 0, 0, 255]).collect();
        let img = Img { data: &src, w: 3, h: 2, stride: 12 };
        let pick = |d: &Vec<u8>| d.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>();
        let mut d = Vec::new();
        assert_eq!(rotate_bgra(&img, 90, &mut d), (2, 3));
        assert_eq!(pick(&d), vec![4, 1, 5, 2, 6, 3]); // xoay phải 90 độ
        assert_eq!(rotate_bgra(&img, 270, &mut d), (2, 3));
        assert_eq!(pick(&d), vec![3, 6, 2, 5, 1, 4]); // xoay trái 90 độ
        assert_eq!(rotate_bgra(&img, 180, &mut d), (3, 2));
        assert_eq!(pick(&d), vec![6, 5, 4, 3, 2, 1]);
    }
}
