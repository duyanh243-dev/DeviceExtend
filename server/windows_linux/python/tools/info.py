"""Project info, printed at the top of the console when the Python build starts (main.py calls show_info())."""

NAME = "DevicesExtend"
VERSION = "v1.0_beta"
AUTHOR = "duyanh243-dev"
GITHUB = "https://github.com/duyanh243-dev/DeviceExtend"
LICENSE = "GNU General Public License v3.0"


def show_info():
    line = "=" * 50
    print(line)
    print(f" {NAME} {VERSION}")
    print(f" Author : {AUTHOR}")
    print(f" GitHub : {GITHUB}")
    print(f" License: {LICENSE}")
    print(line)


if __name__ == "__main__":
    show_info()
