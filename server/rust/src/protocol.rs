//! Phân tích các lệnh văn bản (chuột / phím / cảm ứng / điều khiển) - phần chung cho Windows và Linux.
use crate::monitors::DispRect;

/// Python: `lines = buf.split(b'\n'); buf = lines.pop()`
pub fn split_lines(buf: &mut Vec<u8>, data: &[u8]) -> Vec<Vec<u8>> {
    buf.extend_from_slice(data);
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..buf.len() {
        if buf[i] == b'\n' {
            out.push(buf[start..i].to_vec());
            start = i + 1;
        }
    }
    buf.drain(..start);
    out
}

/// Nhiều lệnh `M,` liên tiếp thì chỉ cần lệnh cuối (mouse_sv*.py).
pub fn skip_redundant_move(lines: &[Vec<u8>], i: usize) -> bool {
    lines[i].starts_with(b"M,") && i + 1 < lines.len() && lines[i + 1].starts_with(b"M,")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    L,
    R,
    M,
}

#[derive(Debug, PartialEq)]
pub enum MouseCmd {
    Move(i32, i32),
    Rel(i32, i32),
    Down(Button),
    Up(Button),
    Wheel(i32),
    HWheel(i32),
}

fn button(s: &str) -> Result<Button, String> {
    match s {
        "L" => Ok(Button::L),
        "R" => Ok(Button::R),
        "M" => Ok(Button::M),
        _ => Err(format!("bad button {s:?}")),
    }
}

fn arg<'a>(p: &[&'a str], i: usize) -> Result<&'a str, String> {
    p.get(i).copied().ok_or_else(|| "missing argument".to_string())
}

fn int(p: &[&str], i: usize) -> Result<i32, String> {
    arg(p, i)?.trim().parse::<i32>().map_err(|e| e.to_string())
}

/// Ok(None) = lệnh lạ, bỏ qua im lặng (giống Python)
pub fn parse_mouse(line: &str) -> Result<Option<MouseCmd>, String> {
    let line = line.trim();
    let p: Vec<&str> = line.split(',').collect();
    Ok(Some(match p[0] {
        "M" => MouseCmd::Move(int(&p, 1)?, int(&p, 2)?),
        "R" => MouseCmd::Rel(int(&p, 1)?, int(&p, 2)?),
        "D" => MouseCmd::Down(button(arg(&p, 1)?)?),
        "U" => MouseCmd::Up(button(arg(&p, 1)?)?),
        "W" => MouseCmd::Wheel(int(&p, 1)?),
        "H" => MouseCmd::HWheel(int(&p, 1)?),
        _ => return Ok(None),
    }))
}

#[derive(Debug, PartialEq)]
pub struct KeyCmd {
    pub vk: u8,
    pub down: bool,
}

pub fn parse_key(line: &str) -> Result<Option<KeyCmd>, String> {
    let p: Vec<&str> = line.trim().split(',').collect();
    if p[0] != "D" && p[0] != "U" {
        return Ok(None);
    }
    let vk = int(&p, 1)?;
    if !(1..=254).contains(&vk) {
        return Err(format!("vk out of range: {vk}"));
    }
    Ok(Some(KeyCmd { vk: vk as u8, down: p[0] == "D" }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchState {
    Down,
    Move,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub id: u32,
    pub state: TouchState,
    pub x: i32,
    pub y: i32,
}

/// `T,n,id,state,x,y,...` (state: 0 down, 1 move, 2 up)
pub fn parse_touch(line: &str, max_touches: usize) -> Result<Vec<Contact>, String> {
    let p: Vec<&str> = line.trim().split(',').collect();
    if p[0] != "T" {
        return Err("not a T command".into());
    }
    let n = int(&p, 1)?;
    if n < 0 || n as usize > max_touches || p.len() != 2 + 4 * n as usize {
        return Err("wrong finger count".into());
    }
    let mut out = Vec::new();
    for i in 0..n as usize {
        let b = 2 + 4 * i;
        let id = int(&p, b)?;
        let st = int(&p, b + 1)?;
        let x = int(&p, b + 2)?;
        let y = int(&p, b + 3)?;
        if id < 0 || id as usize >= max_touches {
            return Err("id/state out of range".into());
        }
        let state = match st {
            0 => TouchState::Down,
            1 => TouchState::Move,
            2 => TouchState::Up,
            _ => return Err("id/state out of range".into()),
        };
        out.push(Contact { id: id as u32, state, x, y });
    }
    Ok(out)
}

/// Tọa độ app (remote_w x remote_h) -> điểm ảnh trong `rect`
pub fn map_to_rect(x: i32, y: i32, remote_w: i32, remote_h: i32, rect: DispRect) -> (i32, i32) {
    let (left, top, right, bottom) = rect;
    let x = x.clamp(0, remote_w - 1) as i64;
    let y = y.clamp(0, remote_h - 1) as i64;
    let px = left as i64 + x * (right - left - 1) as i64 / (remote_w - 1).max(1) as i64;
    let py = top as i64 + y * (bottom - top - 1) as i64 / (remote_h - 1).max(1) as i64;
    (px as i32, py as i32)
}

/// session_ctl: "RES,w,h"
pub fn parse_res(line: &str) -> Result<Option<(i64, i64)>, String> {
    let p: Vec<&str> = line.trim().split(',').collect();
    if p.len() != 3 || p[0] != "RES" {
        return Ok(None);
    }
    let w = p[1].trim().parse::<i64>().map_err(|e| e.to_string())?;
    let h = p[2].trim().parse::<i64>().map_err(|e| e.to_string())?;
    Ok(Some((w, h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_keeping_remainder() {
        let mut buf = Vec::new();
        let l = split_lines(&mut buf, b"M,1,2\nD,L\nM,3");
        assert_eq!(l, vec![b"M,1,2".to_vec(), b"D,L".to_vec()]);
        assert_eq!(buf, b"M,3");
        let l = split_lines(&mut buf, b",4\n");
        assert_eq!(l, vec![b"M,3,4".to_vec()]);
        assert!(buf.is_empty());
    }

    #[test]
    fn coalesces_moves() {
        let lines = vec![b"M,1,1".to_vec(), b"M,2,2".to_vec(), b"D,L".to_vec(), b"M,3,3".to_vec()];
        let kept: Vec<usize> = (0..lines.len()).filter(|&i| !skip_redundant_move(&lines, i)).collect();
        assert_eq!(kept, vec![1, 2, 3]);
    }

    #[test]
    fn mouse_commands() {
        assert_eq!(parse_mouse("M,10,20\r"), Ok(Some(MouseCmd::Move(10, 20))));
        assert_eq!(parse_mouse("D,R"), Ok(Some(MouseCmd::Down(Button::R))));
        assert_eq!(parse_mouse("W,-120"), Ok(Some(MouseCmd::Wheel(-120))));
        assert_eq!(parse_mouse("R,-3,4"), Ok(Some(MouseCmd::Rel(-3, 4))));
        assert_eq!(parse_mouse("Z,1"), Ok(None));
        assert!(parse_mouse("D,X").is_err());
        assert!(parse_mouse("M,1").is_err());
    }

    #[test]
    fn key_commands() {
        assert_eq!(parse_key("D,65"), Ok(Some(KeyCmd { vk: 65, down: true })));
        assert_eq!(parse_key("U,255").is_err(), true);
        assert_eq!(parse_key("X,1"), Ok(None));
    }

    #[test]
    fn touch_frames() {
        let c = parse_touch("T,2,0,0,10,20,1,1,30,40", 10).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Contact { id: 0, state: TouchState::Down, x: 10, y: 20 });
        assert!(parse_touch("T,2,0,0,10,20", 10).is_err());
        assert!(parse_touch("T,1,0,3,1,1", 10).is_err());
        assert!(parse_touch("T,1,10,0,1,1", 10).is_err());
        assert_eq!(parse_touch("T,0", 10).unwrap().len(), 0);
    }

    #[test]
    fn mapping_matches_python() {
        // Python: left + x*(right-left-1)//(W-1)
        assert_eq!(map_to_rect(0, 0, 1920, 1080, (100, 50, 1124, 818)), (100, 50));
        assert_eq!(map_to_rect(1919, 1079, 1920, 1080, (100, 50, 1124, 818)), (1123, 817));
        assert_eq!(map_to_rect(5000, -5, 1920, 1080, (0, 0, 1920, 1080)), (1919, 0));
    }

    #[test]
    fn res_line() {
        assert_eq!(parse_res("RES,1024,768"), Ok(Some((1024, 768))));
        assert_eq!(parse_res("HELLO"), Ok(None));
        assert!(parse_res("RES,a,b").is_err());
    }
}
