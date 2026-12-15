"""Đọc config.cfg (cùng file với bản Rust). Mỗi [mục] = một file Python; tên khóa = tên biến, không phân biệt hoa/thường.

- Thiếu file / thiếu khóa / giá trị sai -> dùng giá trị mặc định đúng bằng giá trị gốc trong mã.
- Có thể chỉ định file khác bằng biến môi trường DEVICESEXTEND_CONFIG.
- set_value() chỉ sửa đúng 1 dòng, GIỮ NGUYÊN toàn bộ chú thích trong file.
"""
import configparser
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PATH = os.environ.get("DEVICESEXTEND_CONFIG") or os.path.join(ROOT, "config.cfg")

_TRUE = ("true", "yes", "1", "on")
_FALSE = ("false", "no", "0", "off")


def _parser():
    cp = configparser.ConfigParser(interpolation=None, inline_comment_prefixes=None)
    cp.optionxform = str.lower
    try:
        cp.read(PATH, encoding="utf-8")
    except (OSError, configparser.Error):
        pass
    return cp


def get_str(section, key, default=""):
    return _parser().get(section, key, fallback=default).strip()


def get_bool(section, key, default):
    v = get_str(section, key, "").lower()
    if v in _TRUE:
        return True
    if v in _FALSE:
        return False
    return default


def get_int(section, key, default):
    try:
        return int(float(get_str(section, key, "")))
    except ValueError:
        return default


def get_float(section, key, default):
    try:
        return float(get_str(section, key, ""))
    except ValueError:
        return default


def get_num(section, key, default):
    """Số nguyên nếu viết là số nguyên, ngược lại số thực (dùng cho giây)."""
    v = get_str(section, key, "")
    try:
        return int(v)
    except ValueError:
        try:
            return float(v)
        except ValueError:
            return default


def get_rect(section, key, default=None):
    """'left,top,right,bottom' -> tuple 4 số nguyên; để trống / sai -> default."""
    v = get_str(section, key, "")
    try:
        parts = tuple(int(p) for p in re.split(r"[,\s]+", v.strip("()[] ")) if p)
    except ValueError:
        return default
    return parts if len(parts) == 4 else default


# ---- ghi: sửa đúng 1 dòng, không đụng tới chú thích -----------------------------------------
def _read_lines():
    try:
        with open(PATH, "r", encoding="utf-8") as f:
            return f.read().splitlines()
    except OSError:
        return []


def _write_lines(lines):
    tmp = PATH + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    os.replace(tmp, PATH)


def set_value(section, key, value):
    lines = _read_lines()
    sec_re = re.compile(r"^\s*\[\s*" + re.escape(section) + r"\s*\]\s*$", re.I)
    any_sec = re.compile(r"^\s*\[")
    key_re = re.compile(r"^\s*" + re.escape(key) + r"\s*[=:]", re.I)
    start = next((i for i, l in enumerate(lines) if sec_re.match(l)), None)
    if start is None:
        if lines and lines[-1].strip():
            lines.append("")
        lines += [f"[{section}]", f"{key} = {value}"]
        return _write_lines(lines)
    end = len(lines)
    for i in range(start + 1, len(lines)):
        if any_sec.match(lines[i]):
            end = i
            break
    for i in range(start + 1, end):
        if key_re.match(lines[i]):
            lines[i] = f"{key} = {value}"
            return _write_lines(lines)
    last = start
    for i in range(start + 1, end):
        if lines[i].strip() and not lines[i].lstrip().startswith(("#", ";")):
            last = i
    lines.insert(last + 1, f"{key} = {value}")
    _write_lines(lines)


def ensure_keys(section, defaults):
    """Thêm các khóa còn thiếu (giữ nguyên khóa đã có). Trả về True nếu có ghi."""
    cp = _parser()
    changed = False
    for key, value in defaults.items():
        if not cp.has_option(section, key):
            set_value(section, key, value)
            changed = True
    return changed
