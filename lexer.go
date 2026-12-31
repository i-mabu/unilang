// 📌 字句解析
package main

import (
	"fmt"
	"strconv"
	"strings"
	"unicode"
)

type Token struct {
	Kind string // 💡 num / str / ident / kw / sym / eof
	Text string
	Num  float64
	Line int
}

var keywords = map[string]bool{
	"let": true, "if": true, "else": true, "while": true, "for": true,
	"in": true, "fn": true, "return": true, "break": true,
	"continue": true, "true": true, "false": true, "null": true,
	"class": true, "this": true, "try": true, "catch": true, "throw": true,
	"async": true, "await": true, "extends": true, "super": true,
	"static": true, "private": true, "public": true,
	"switch": true, "case": true, "default": true, "match": true,
	"when": true, "finally": true, "lambda": true, "struct": true,
}

func lex(src string) ([]Token, error) {
	var toks []Token
	line := 1
	i := 0
	r := []rune(src)
	for i < len(r) {
		c := r[i]
		if c == '\n' {
			line++
			i++
			continue
		}
		if unicode.IsSpace(c) {
			i++
			continue
		}
		if c == '#' || (c == '/' && i+1 < len(r) && r[i+1] == '/') {
			for i < len(r) && r[i] != '\n' {
				i++
			}
			continue
		}
		if unicode.IsDigit(c) {
			start := i
			for i < len(r) && (unicode.IsDigit(r[i]) || r[i] == '.') {
				i++
			}
			text := string(r[start:i])
			v, err := strconv.ParseFloat(text, 64)
			if err != nil {
				return nil, fmt.Errorf("%d行目: 数値が不正です: %s", line, text)
			}
			toks = append(toks, Token{"num", text, v, line})
			continue
		}
		if c == '"' || c == '\'' {
			quote := c
			i++
			var sb strings.Builder
			for i < len(r) && r[i] != quote {
				if r[i] == '\\' && i+1 < len(r) {
					i++
					switch r[i] {
					case 'n':
						sb.WriteRune('\n')
					case 't':
						sb.WriteRune('\t')
					default:
						sb.WriteRune(r[i])
					}
					i++
					continue
				}
				sb.WriteRune(r[i])
				i++
			}
			if i >= len(r) {
				return nil, fmt.Errorf("%d行目: 文字列が閉じていません", line)
			}
			i++
			toks = append(toks, Token{"str", sb.String(), 0, line})
			continue
		}
		if unicode.IsLetter(c) || c == '_' {
			start := i
			for i < len(r) && (unicode.IsLetter(r[i]) || unicode.IsDigit(r[i]) || r[i] == '_') {
				i++
			}
			text := string(r[start:i])
			kind := "ident"
			if keywords[text] {
				kind = "kw"
			}
			toks = append(toks, Token{kind, text, 0, line})
			continue
		}
		two := ""
		if i+1 < len(r) {
			two = string(r[i : i+2])
		}
		if two == "==" || two == "!=" || two == "<=" || two == ">=" || two == "&&" || two == "||" || two == "=>" {
			toks = append(toks, Token{"sym", two, 0, line})
			i += 2
			continue
		}
		if strings.ContainsRune("+-*/%<>=!(){}[],:;.", c) {
			toks = append(toks, Token{"sym", string(c), 0, line})
			i++
			continue
		}
		return nil, fmt.Errorf("%d行目: 不明な文字 %q", line, c)
	}
	toks = append(toks, Token{"eof", "", 0, line})
	return toks, nil
}
