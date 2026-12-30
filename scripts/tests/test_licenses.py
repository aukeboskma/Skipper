#!/usr/bin/env python3
"""python3 scripts/tests/test_licenses.py"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from licenses import allowed  # noqa: E402


class Allowed(unittest.TestCase):
    def test_expressions(self):
        for yes in (
            "MIT",
            "MIT/Apache-2.0",
            "GPL-3.0-only OR MIT",
            "Apache-2.0 WITH LLVM-exception",
            "(MIT OR GPL-2.0-only) AND Unicode-3.0",
        ):
            self.assertTrue(allowed(yes), yes)
        for no in (
            None,
            "",
            "GPL-3.0-only",
            "MIT AND AGPL-3.0-only",
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "(MIT OR ISC) AND SSPL-1.0",
        ):
            self.assertFalse(allowed(no), str(no))


if __name__ == "__main__":
    unittest.main()
