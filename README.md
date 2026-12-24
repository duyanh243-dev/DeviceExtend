# DeviceExtend
(Currently under development, A beta release is expected in the coming days.)

## 1. What is DeviceExtend?

DeviceExtend is an application that turns other devices into extended displays for your computer. It helps you put old or unused devices to good use and reduces wasted hardware.

## 2. Features

- **General:** Low-latency screen streaming over a local area network (LAN).
- **Platform-specific:** Audio, multi-touch, multi-orientation screen rotation, and resolution syncing, depending on the operating system.
- **Other:** No additional features are planned at this time.

## 3. System Requirements

- **Server (PC):** Windows 10/11, Linux, or macOS 10.13 and later.
- **Client:** Android 6.0 and later, iOS 8 and later, or Windows 10 Mobile.

## 4. Getting Started

- **Server (PC):** Launch the application and complete the initial setup if prompted. Install any additional components (plugins) if the program asks you to. When setup is complete, wait for the `Waiting for Device` status.
- **Client:** Install the app package for your device's operating system, then connect to the server on the same local network.

*Full user guide: coming soon.*

## 5. Known Limitations

- **Display issues:** Some devices may show a black screen or fail to decode the video. Try switching the decoder between H.264 and MJPEG, and turn off any extra features that are enabled.
- **macOS:** Some compatibility issues remain. Only streaming of the main display is currently supported. Only the Rust version is available for macOS.
- **Linux:** There may still be minor undiscovered bugs. The Python version is recommended.