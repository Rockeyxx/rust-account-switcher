#!/usr/bin/env python3
"""Prints the inputs of recipe_transforms.jsonl."""
from recipes import TEXTS, call
from token_of_riot import TOKEN

PIPELINES = [
    "", " ", "|", "a|b", "a|b(", "a|b()", "a|(x)", " a | b(c) ", "a|b(c)|d(e)", "a|b(c) d(e)", "a|b(c)||d(e)", "a|b|replaceAll(b,c)",
    "a.b|replaceFirst(., )", "a.b.c|replaceFirst('.','-')", "a.b.c|replaceLast('.','-')", "a.b.c|replaceAll(\".\",\"-\")",
    "a,b|replaceAll(',','-')", "a|replaceAll(a)", "a|replaceAll('','x')", "a|REPLACEALL(a,b,c)", "abcdef|substring(2)",
    "abcdef|substring(1:3)|replaceAll(b,(x))", "abcdef|substring(1,2)", "abcdef|unknown(1)", "a|b(c(d)e)f", "a|b('(')", "a|b(')')", "x|ê(a)|replaceAll(x,y)",
    "x|é(a)", "x|_(a)", "x|1(a)", "a\\|b|replaceAll(b,c)", "C:\\a|b\\c.txt", "%a%|replaceAll(%,)", "a|replaceAll(a, ' b ')", "a|replaceAll(\"a\",'it\"s')",
    f"{TOKEN}|jwtClaim(sub)", f"{TOKEN}|jwtClaim('{{acct.game_name}}#{{acct.tag_line}}')", f"{TOKEN}|jwtClaim(missing)",
    f"{TOKEN}|jwtClaim(n)", f"{TOKEN}|jwtClaim()", f"{TOKEN}|jwtClaim(sub)|substring(:8)|replaceAll(1,x)", f"{TOKEN}|jwtClaim(sub,acct)",
]
for text in [*(t for t in TEXTS if "|" in t), *PIPELINES]:
    call("PortSplitTransformPipeline", text)
    call("PortApplyVariableTransformPipeline", text)
    call("PortCollectTransforms", text.partition("|")[2])
for text in ["f(a)", " f ( a )", "f(a) rest", "f(a", "f)a(", "(a)", "f(a(b)c)d", "f_1(x,y) | g()", "ª(a)", "µ(a)", "×(a)", "٣(a)", "f('a,b')", "f()"]:
    call("PortParseLeadingFuncCall", text)
for text in ["", " ", ",", "a,", ",a", "a, b ,c", "'a,b',c", "\"a'b\",c", "'a", "a'b'c", "' a '", "ü,'日,本'"]:
    call("PortSplitFuncArgs", text)
for text in ["'a'", "\"a\"", "'a\"", "'", "''", " 'a' ", "a'", "'日本'"]:
    call("PortUnquoteArg", text)
for text, old, new in [("a.b.c", ".", ""), ("a.b", "x", "y"), ("aaa", "aa", "b"), ("", "", "x"), ("日本日", "日", "ü"), ("ab", "", "x")]:
    call("PortReplaceFirst", text, old, new)
    call("PortReplaceLast", text, old, new)
for text in ["abcdef", "aübc", ""]:
    for spec in ["", " ", "0", "2", "6", "7", "-1", "+1", "x", "1:3", ":2", "2:", ":", " 1 : 4 ", "4:1", "9:", "3:99", "-1:-1", "x:y", "1:2:3", "99999999999999999999", "0:2", "2:3"]:
        # A Rust text cannot hold half of the ü.
        if not (text == "aübc" and spec in ["2", ":2", "2:", "0:2", "2:3"]):
            call("PortSubstringArg", text, spec)
