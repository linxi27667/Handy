#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Unit tests for scripts/handy_hotwords.py validation and import CLI."""
import io
import json
import os
import tempfile
import unittest
from contextlib import redirect_stdout

import handy_hotwords as hh


class HandyHotwordsTest(unittest.TestCase):
    def test_classify_all_rule_forms_and_guards(self):
        self.assertEqual(hh.classify(""), ("empty", ""))
        self.assertEqual(hh.classify("# comment"), ("comment", ""))
        self.assertEqual(hh.classify("STM32|STM三二|思替M三二"), ("alias", "STM32"))
        self.assertEqual(hh.classify(r"(?i)\bwebsocket\b = WebSocket"), ("regex", "WebSocket"))
        self.assertEqual(hh.classify(r"\[breath\] ="), ("regex", ""))
        self.assertEqual(hh.classify("~微控制器"), ("phonetic", "微控制器"))

        # Safety guards: risky substring-deleting alias, short/non-Han phonetic, bad regex
        kind, detail = hh.classify("CAN|CAN总线")
        self.assertEqual(kind, "invalid")
        self.assertIn("would delete text", detail)

        kind, _ = hh.classify("~短词")
        self.assertEqual(kind, "invalid")

        kind, _ = hh.classify("~STM32芯片")
        self.assertEqual(kind, "invalid")

        kind, detail = hh.classify("([broken = x")
        self.assertEqual(kind, "invalid")
        self.assertIn("bad regex", detail)

    def test_validate_lines_handles_bom_duplicates_and_errors(self):
        lines = [
            "\ufeff# header",
            "STM32|STM三二",
            "STM32|STM三二",
            "~微控制器",
            r"\[sil\] =",
            "CAN|CAN总线",
            "~两字",
        ]
        report = hh.validate_lines(lines)
        self.assertFalse(report["ok"])
        self.assertEqual(report["valid_total"], 3)
        self.assertEqual(report["counts"], {"alias": 1, "regex": 1, "phonetic": 1})
        self.assertEqual(len(report["duplicates"]), 1)
        self.assertEqual(len(report["errors"]), 2)
        self.assertEqual([e["line"] for e in report["errors"]], [6, 7])

    def test_cli_import_validate_list_and_check_with_custom_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = os.path.join(tmp, "zh_hotwords.txt")
            src = os.path.join(tmp, "incoming.txt")
            with open(src, "w", encoding="utf-8-sig") as f:
                f.write(
                    "# 工程师词表\n"
                    "STM32|STM三二\n"
                    "TypeScript|TS脚本\n"
                    r"(?i)websocket = WebSocket" + "\n"
                    r"\[breath\] =" + "\n"
                )

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = hh.main(["validate", src, "--json"])
            self.assertEqual(rc, 0)
            payload = json.loads(buf.getvalue())
            self.assertTrue(payload["ok"])
            self.assertEqual(payload["valid_total"], 4)

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = hh.main(["--file", target, "import", src])
            self.assertEqual(rc, 0)
            self.assertTrue(os.path.isfile(target))

            # Re-importing the same file skips duplicates cleanly.
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = hh.main(["--file", target, "import", src])
            self.assertEqual(rc, 0)
            self.assertIn("新增 0 条，跳过 4 条，无效 0 条", buf.getvalue())

            # Preview transformation on mixed engineering dictation.
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = hh.main(["--file", target, "check", "用STM三二[breath]连websocket和TS脚本"])
            self.assertEqual(rc, 0)
            self.assertIn("OUT: 用STM32连WebSocket和TypeScript", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
