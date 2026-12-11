"""Quick packaging checks before downloading the Android toolchain."""
import unittest
from unittest.mock import patch

import build_apk as apk


class Versions(unittest.TestCase):
    def test_channels_share_increasing_codes(self):
        base = apk.VERSION_NAME
        dev = apk.ci_version("dev", 41, "kyorin")
        stable = apk.ci_version("stable", 42, f"v{base}")
        self.assertEqual(dev, (f"{base}-dev.41", apk.VERSION_CODE + 41))
        self.assertEqual(stable, (base, dev[1] + 1))
        self.assertEqual(apk.ci_version("custom", 43, "branch")[0], f"{base}-custom.43")

    def test_invalid_builds(self):
        for args in [("stable", 1, "vwrong"), ("dev", 0, ""), ("dev", 2_100_000_000, ""),
                     ("unknown", 1, "")]:
            with self.assertRaises(ValueError):
                apk.ci_version(*args)

    def test_manifest_and_asset_label_agree(self):
        with patch.dict("os.environ", KYORIN_CHANNEL="dev", GITHUB_RUN_NUMBER="93",
                        GITHUB_REF_NAME="kyorin"):
            self.assertEqual(apk.version_name(None), f"{apk.VERSION_NAME}-dev.93")
            self.assertEqual(apk.apk_version()[1], apk.VERSION_CODE + 93)

    def test_local_build_is_unchanged(self):
        with patch.dict("os.environ", clear=True):
            self.assertEqual(apk.apk_version(), (apk.VERSION_NAME, apk.VERSION_CODE))


if __name__ == "__main__":
    unittest.main()
