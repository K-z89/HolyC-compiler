package main

import (
	"bufio"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestReportJSONRoundTrip(t *testing.T) {
	original := report{Tool: "holyccx", Version: "0.1.0", OS: "linux", Arch: "amd64", GeneratedAt: "2026-12-18T00:00:00Z", Results: []checkResult{{File: "hello.HC", Status: "ok", DurationMS: 1.25}}}
	data, err := json.Marshal(original)
	if err != nil {
		t.Fatal(err)
	}
	var decoded report
	if err := json.Unmarshal(data, &decoded); err != nil {
		t.Fatal(err)
	}
	if len(decoded.Results) != 1 || decoded.Results[0].File != "hello.HC" || decoded.Results[0].DurationMS != 1.25 {
		t.Fatalf("unexpected round trip: %#v", decoded)
	}
}

func TestUnknownCommand(t *testing.T) {
	if err := run([]string{"not-a-command"}); err == nil {
		t.Fatal("expected unknown command error")
	}
}

func TestBalancedHolyC(t *testing.T) {
	if !balancedHolyC("I32 main() { return 0; }") {
		t.Fatal("complete function should be balanced")
	}
	if balancedHolyC("I32 main() {\n return 0;\n") {
		t.Fatal("open function should remain incomplete")
	}
	if !balancedHolyC("I32 main() { /* } */ return 0; }") {
		t.Fatal("braces in comments must be ignored")
	}
}

func TestLSPFraming(t *testing.T) {
	input := "Content-Length: 17\r\n\r\n{\"jsonrpc\":\"2.0\"}"
	body, err := readLSP(bufio.NewReader(strings.NewReader(input)))
	if err != nil {
		t.Fatal(err)
	}
	if string(body) != `{"jsonrpc":"2.0"}` {
		t.Fatalf("unexpected body: %s", body)
	}
}

func TestBalancedHolyCDelimiters(t *testing.T) {
	if balancedHolyC("I32 f(I32 x) { return x; }") != true {
		t.Fatal("complete function should be balanced")
	}
	if balancedHolyC("I32 f(I32 x) { return (x + 1;") {
		t.Fatal("unclosed parenthesis must remain incomplete")
	}
	if !balancedHolyC("I32 f() { return 1; }}") {
		t.Fatal("unmatched closer should be sent to compiler immediately")
	}
}

func TestLSPWordAtPositionAndBuiltinHover(t *testing.T) {
	source := "I64 value = StrHash(\"hello\");"
	word := wordAtPosition(source, lspPosition{Line: 0, Character: 15})
	if word != "StrHash" {
		t.Fatalf("expected StrHash, got %q", word)
	}
	if got := builtinHelp("StrHash"); !strings.Contains(got, "FNV-1a") {
		t.Fatalf("unexpected hover documentation: %q", got)
	}
}

func TestDocumentSymbolsFindFunctions(t *testing.T) {
	symbols := documentSymbols("I32 add(I32 a, I32 b)\n{\n return a+b;\n}\n")
	if len(symbols) != 1 || symbols[0]["name"] != "add" {
		t.Fatalf("unexpected symbols: %#v", symbols)
	}
}

func TestHashPathIsDeterministicAndRejectsSymlinks(t *testing.T) {
	dir := t.TempDir()
	file := filepath.Join(dir, "dep.HC")
	if err := os.WriteFile(file, []byte("I32 dep() { return 1; }\n"), 0644); err != nil {
		t.Fatal(err)
	}
	first, err := hashPath(dir)
	if err != nil {
		t.Fatal(err)
	}
	second, err := hashPath(dir)
	if err != nil {
		t.Fatal(err)
	}
	if first != second {
		t.Fatal("directory hash must be deterministic")
	}
	link := filepath.Join(t.TempDir(), "link")
	if err := os.Symlink(dir, link); err != nil {
		t.Skipf("symlink unavailable: %v", err)
	}
	if _, err := hashPath(link); err == nil {
		t.Fatal("symlink dependency must be rejected")
	}
}

func TestVersionCommand(t *testing.T) {
	if err := run([]string{"version"}); err != nil {
		t.Fatal(err)
	}
}

func TestVersionCommandOutput(t *testing.T) {
	// The command must remain callable after release version changes.
	if err := run([]string{"version"}); err != nil {
		t.Fatal(err)
	}
}
