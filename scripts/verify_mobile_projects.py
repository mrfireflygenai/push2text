#!/usr/bin/env python3
"""Verify Android and iOS mobile keyboard projects without needing mobile hardware.

Checks:
  1. AndroidManifest.xml & all Android XML resources parse cleanly; RECORD_AUDIO present,
     zero INTERNET/ACCESS_NETWORK_STATE permissions, allowBackup=false, IME service declared.
  2. iOS Info.plist files parse cleanly; Keyboard Extension has RequestsOpenAccess = False
     and NSExtensionPointIdentifier = com.apple.keyboard-service.
  3. Generated UniFFI Kotlin and Swift bindings exist and export every FFI symbol referenced
     by Push2Text mobile wrappers.
  4. Zero forbidden network/HTTP/TLS APIs in mobile Kotlin, Swift, or Gradle files.
  5. Zero personal /home/<user> paths in mobile projects or scripts.
"""

from __future__ import annotations

import plistlib
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
ANDROID_DIR = ROOT_DIR / "apps" / "mobile-android"
IOS_DIR = ROOT_DIR / "apps" / "mobile-ios"

ANDROID_NS = "{http://schemas.android.com/apk/res/android}"

FORBIDDEN_NET_PATTERNS = [
    r"\bURLSession\b",
    r"\bNWConnection\b",
    r"\bCFNetwork\b",
    r"\bNSURLConnection\b",
    r"\bOkHttpClient\b",
    r"\bokhttp3\b",
    r"\bRetrofit\b",
    r"\bHttpURLConnection\b",
    r"\bjava\.net\.Socket\b",
    r"\bktor\.client\b",
    r"\bAlamofire\b",
]


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def verify_android() -> None:
    manifest_path = ANDROID_DIR / "app" / "src" / "main" / "AndroidManifest.xml"
    if not manifest_path.is_file():
        fail(f"Missing {manifest_path}")

    tree = ET.parse(manifest_path)
    root = tree.getroot()

    perms = [el.attrib.get(f"{ANDROID_NS}name", "") for el in root.findall("uses-permission")]
    if "android.permission.RECORD_AUDIO" not in perms:
        fail("AndroidManifest.xml missing android.permission.RECORD_AUDIO")
    for p in perms:
        if "INTERNET" in p or "NETWORK" in p:
            fail(f"Forbidden network permission in AndroidManifest.xml: {p}")

    app_el = root.find("application")
    if app_el is None:
        fail("AndroidManifest.xml missing <application>")
    if app_el.attrib.get(f"{ANDROID_NS}allowBackup") != "false":
        fail("AndroidManifest.xml must set android:allowBackup=\"false\"")

    services = [el.attrib.get(f"{ANDROID_NS}name", "") for el in app_el.findall("service")]
    if ".ime.Push2TextImeService" not in services:
        fail("AndroidManifest.xml missing .ime.Push2TextImeService")

    res_xml_count = 0
    for xml_file in (ANDROID_DIR / "app" / "src" / "main" / "res").rglob("*.xml"):
        ET.parse(xml_file)
        res_xml_count += 1

    kt_ffi = (
        ANDROID_DIR / "app" / "src" / "main" / "java" / "org" / "push2text" / "ime" / "ffi" / "push2text_asr_ffi.kt"
    )
    if not kt_ffi.is_file():
        fail(f"Missing generated Kotlin UniFFI bindings at {kt_ffi}")
    kt_src = kt_ffi.read_text(encoding="utf-8")

    required_kt_symbols = [
        "package org.push2text.ime.ffi",
        "open class Push2TextEngine",
        "data class FfiAsrConfig",
        "data class FfiReplacementRule",
        "data class FfiTranscriptionResult",
        "sealed class FfiAsrException",
        "fun `transcribePcm16Le`",
        "fun `validateModelDir`",
        "fun `computePcm16Rms`",
        "fun `coreVersion`",
    ]
    for sym in required_kt_symbols:
        if sym not in kt_src:
            fail(f"Generated Kotlin FFI missing expected symbol: {sym}")

    print(f"OK [Android]: manifest clean (perms={perms}), {res_xml_count} XML resources valid, UniFFI Kotlin symbols verified")


def verify_ios() -> None:
    app_plist_path = IOS_DIR / "Push2TextApp" / "Info.plist"
    ext_plist_path = IOS_DIR / "Push2TextKeyboard" / "Info.plist"
    for p in [app_plist_path, ext_plist_path]:
        if not p.is_file():
            fail(f"Missing iOS plist: {p}")

    with open(app_plist_path, "rb") as f:
        app_plist = plistlib.load(f)
    if not app_plist.get("NSMicrophoneUsageDescription"):
        fail("Push2TextApp/Info.plist missing NSMicrophoneUsageDescription")

    with open(ext_plist_path, "rb") as f:
        ext_plist = plistlib.load(f)
    ns_ext = ext_plist.get("NSExtension", {})
    if ns_ext.get("NSExtensionPointIdentifier") != "com.apple.keyboard-service":
        fail("Push2TextKeyboard/Info.plist has wrong NSExtensionPointIdentifier")
    attrs = ns_ext.get("NSExtensionAttributes", {})
    if attrs.get("RequestsOpenAccess") is not False:
        fail("Push2TextKeyboard/Info.plist MUST enforce RequestsOpenAccess = false")

    swift_ffi = IOS_DIR / "Push2TextKit" / "Sources" / "Push2TextAsrFFI" / "Push2TextAsrFFI.swift"
    swift_hdr = IOS_DIR / "Push2TextKit" / "Sources" / "Push2TextAsrFFI" / "Push2TextAsrFFIInternal.h"
    if not swift_ffi.is_file() or not swift_hdr.is_file():
        fail("Missing generated Swift UniFFI bindings in Push2TextKit/Sources/Push2TextAsrFFI/")
    swift_src = swift_ffi.read_text(encoding="utf-8")

    required_swift_symbols = [
        "open class Push2TextEngine",
        "public struct FfiAsrConfig",
        "public struct FfiReplacementRule",
        "public struct FfiTranscriptionResult",
        "public enum FfiAsrError",
        "open func transcribeF32WithSampleRate",
        "public func validateModelDir",
        "public func computeF32Rms",
        "public func coreVersion",
    ]
    for sym in required_swift_symbols:
        if sym not in swift_src:
            fail(f"Generated Swift FFI missing expected symbol: {sym}")

    pkg_swift = IOS_DIR / "Push2TextKit" / "Package.swift"
    if not pkg_swift.is_file():
        fail("Missing Push2TextKit/Package.swift")

    test_files = list((IOS_DIR / "Push2TextKit" / "Tests" / "Push2TextCoreTests").glob("*.swift"))
    if len(test_files) < 5:
        fail(f"Expected >=5 Swift core unit test files, found {len(test_files)}")

    print(f"OK [iOS]: plists valid (RequestsOpenAccess=False), UniFFI Swift symbols verified, {len(test_files)} Swift test files present")


def verify_zero_network_and_clean_room() -> None:
    net_regex = re.compile("|".join(FORBIDDEN_NET_PATTERNS))
    home_regex = re.compile(r"/home/[a-zA-Z0-9_-]+")

    scanned = 0
    for base in [ANDROID_DIR, IOS_DIR, ROOT_DIR / "scripts", ROOT_DIR / "crates" / "asr-ffi"]:
        for path in base.rglob("*"):
            if not path.is_file():
                continue
            if path.suffix not in {".kt", ".kts", ".swift", ".xml", ".plist", ".yml", ".rs", ".toml", ".sh", ".py"}:
                continue
            if "ffi" in path.parts and path.name in {"push2text_asr_ffi.kt", "Push2TextAsrFFI.swift"}:
                # Generated UniFFI files use JNA/C FFI only; scan everything else too except comments
                pass
            text = path.read_text(encoding="utf-8", errors="ignore")
            scanned += 1
            if m := net_regex.search(text):
                fail(f"Forbidden network API '{m.group(0)}' found in {path}")
            if m := home_regex.search(text):
                fail(f"Personal home path '{m.group(0)}' found in {path}")

    print(f"OK [Security & Clean-Room]: scanned {scanned} mobile/FFI/script files — 0 network APIs, 0 personal paths")


def main() -> None:
    verify_android()
    verify_ios()
    verify_zero_network_and_clean_room()


if __name__ == "__main__":
    main()
