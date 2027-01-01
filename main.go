// 📌 UniLang CLI
package main

import (
	"fmt"
	"os"
	"strings"
)

const version = "0.2.2"

var langTargets = []string{"python", "javascript", "typescript", "go", "ruby", "php", "rust", "java", "csharp", "kotlin", "swift", "c", "cpp"}
var formatTargets = []string{"json", "yaml", "toml", "xml", "csv", "markdown", "html"}

func contains(list []string, s string) bool {
	for _, v := range list {
		if v == s {
			return true
		}
	}
	return false
}

func main() {
	args := os.Args[1:]
	if err := run(args); err != nil {
		fmt.Fprintln(os.Stderr, "エラー:", err)
		os.Exit(1)
	}
	// 💡 通常の成功終了時のみキャッシュ付き更新通知を stderr へ出す
	if len(args) > 0 && args[0] != "self-update" && args[0] != "--version" && args[0] != "version" {
		maybeNotifyUpdate()
	}
}

func run(args []string) error {
	if len(args) == 0 {
		fmt.Println("使い方: unilang run <file.uni> / unilang convert --to <target> <file.uni> / unilang convert --from <format> <file> / unilang targets / unilang self-update [--check] / unilang --version")
		return nil
	}
	if args[0] == "self-update" {
		return runSelfUpdate(args[1:])
	}
	switch args[0] {
	case "--version", "version":
		fmt.Println("unilang", version)
		return nil
	case "targets":
		fmt.Println("言語:", strings.Join(langTargets, ", "))
		fmt.Println("形式:", strings.Join(formatTargets, ", "))
		fmt.Println("逆変換: json, csv, yaml, toml, 全13言語（各言語は部分集合）")
		return nil
	case "run":
		if len(args) < 2 {
			return fmt.Errorf("ファイルを指定してください")
		}
		src, err := os.ReadFile(args[1])
		if err != nil {
			return err
		}
		prog, err := parse(string(src))
		if err != nil {
			return err
		}
		if err := checkProgram(prog); err != nil {
			return err
		}
		out, _, err := runProgram(prog)
		fmt.Print(out)
		return err
	case "convert":
		var to, from, out, file string
		rest := args[1:]
		for i := 0; i < len(rest); i++ {
			switch rest[i] {
			case "--to":
				if i+1 >= len(rest) {
					return fmt.Errorf("--to には変換先を指定してください")
				}
				i++
				to = rest[i]
			case "--from":
				if i+1 >= len(rest) {
					return fmt.Errorf("--from には変換元を指定してください")
				}
				i++
				from = rest[i]
			case "-o":
				if i+1 >= len(rest) {
					return fmt.Errorf("-o には出力先ファイルを指定してください")
				}
				i++
				out = rest[i]
			default:
				file = rest[i]
			}
		}
		if file == "" {
			return fmt.Errorf("ファイルを指定してください")
		}
		src, err := os.ReadFile(file)
		if err != nil {
			return err
		}
		var result string
		if from != "" {
			result, err = fromFormat(from, string(src))
			if err != nil {
				return err
			}
		} else {
			if to == "" {
				return fmt.Errorf("--to を指定してください")
			}
			prog, err := parse(string(src))
			if err != nil {
				return err
			}
			if err := checkProgram(prog); err != nil {
				return err
			}
			if contains(langTargets, to) {
				result, err = generate(prog, to)
			} else if contains(formatTargets, to) {
				_, env, runErr := runProgram(prog)
				if runErr != nil {
					return runErr
				}
				result, err = convertFormat(env, to)
			} else {
				return fmt.Errorf("未対応の変換先です: %s", to)
			}
			if err != nil {
				return err
			}
		}
		if out != "" {
			return os.WriteFile(out, []byte(result), 0o644)
		}
		fmt.Print(result)
		return nil
	}
	return fmt.Errorf("不明なコマンドです: %s", args[0])
}
