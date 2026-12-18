package main

import (
	"bufio"
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
)

// ---------- Language Server Protocol (stdio, JSON-RPC 2.0) ----------
type lspMessage struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id,omitempty"`
	Method  string          `json:"method,omitempty"`
	Params  json.RawMessage `json:"params,omitempty"`
	Result  any             `json:"result,omitempty"`
	Error   *lspError       `json:"error,omitempty"`
}
type lspError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}
type lspPosition struct {
	Line      int `json:"line"`
	Character int `json:"character"`
}
type lspRange struct {
	Start lspPosition `json:"start"`
	End   lspPosition `json:"end"`
}
type lspDiagnostic struct {
	Range    lspRange `json:"range"`
	Severity int      `json:"severity"`
	Source   string   `json:"source"`
	Message  string   `json:"message"`
}
type textDocument struct {
	URI  string `json:"uri"`
	Text string `json:"text"`
}
type documentChange struct {
	Text string `json:"text"`
}
type publishParams struct {
	URI         string          `json:"uri"`
	Diagnostics []lspDiagnostic `json:"diagnostics"`
}

func readLSP(r *bufio.Reader) ([]byte, error) {
	length := -1
	for {
		line, err := r.ReadString('\n')
		if err != nil {
			return nil, err
		}
		line = strings.TrimSpace(line)
		if line == "" {
			break
		}
		if strings.HasPrefix(strings.ToLower(line), "content-length:") {
			n, e := strconv.Atoi(strings.TrimSpace(strings.SplitN(line, ":", 2)[1]))
			if e != nil {
				return nil, e
			}
			length = n
		}
	}
	if length < 0 || length > 16*1024*1024 {
		return nil, fmt.Errorf("invalid LSP Content-Length %d", length)
	}
	body := make([]byte, length)
	_, err := io.ReadFull(r, body)
	return body, err
}
func writeLSP(w io.Writer, v any) error {
	b, e := json.Marshal(v)
	if e != nil {
		return e
	}
	_, e = fmt.Fprintf(w, "Content-Length: %d\r\n\r\n", len(b))
	if e != nil {
		return e
	}
	_, e = w.Write(b)
	return e
}
func rawJSON(v any) json.RawMessage { b, _ := json.Marshal(v); return b }
func lspResponse(id json.RawMessage, result any) lspMessage {
	return lspMessage{JSONRPC: "2.0", ID: id, Result: result}
}
func lsp(args []string) error {
	if len(args) > 0 {
		return errors.New("lsp uses stdio; start it without arguments")
	}
	in := bufio.NewReader(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	docs := map[string]string{}
	for {
		body, err := readLSP(in)
		if err == io.EOF {
			return nil
		}
		if err != nil {
			return err
		}
		var msg lspMessage
		if err = json.Unmarshal(body, &msg); err != nil {
			continue
		}
		switch msg.Method {
		case "initialize":
			_ = writeLSP(out, lspResponse(msg.ID, map[string]any{"capabilities": map[string]any{"textDocumentSync": 1, "documentFormattingProvider": false, "hoverProvider": true, "documentSymbolProvider": true, "completionProvider": map[string]any{"resolveProvider": false, "triggerCharacters": []string{"."}}}, "serverInfo": map[string]string{"name": "HolyCC Language Server", "version": version}}))
		case "initialized":
		case "textDocument/hover":
			var p struct {
				TextDocument struct {
					URI string `json:"uri"`
				} `json:"textDocument"`
				Position lspPosition `json:"position"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			word := wordAtPosition(docs[p.TextDocument.URI], p.Position)
			if doc := builtinHelp(word); doc != "" {
				_ = writeLSP(out, lspResponse(msg.ID, map[string]any{"contents": map[string]string{"kind": "markdown", "value": doc}}))
			} else {
				_ = writeLSP(out, lspResponse(msg.ID, nil))
			}
		case "textDocument/documentSymbol":
			var p struct {
				TextDocument struct {
					URI string `json:"uri"`
				} `json:"textDocument"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			_ = writeLSP(out, lspResponse(msg.ID, documentSymbols(docs[p.TextDocument.URI])))
		case "textDocument/completion":
			items := []map[string]any{}
			for _, word := range []string{"U0", "U8", "U16", "U32", "U64", "I0", "I8", "I16", "I32", "I64", "F64", "Bool", "if", "else", "while", "do", "for", "switch", "case", "default", "break", "continue", "return", "class", "union", "extern", "import", "Print", "Malloc", "Free", "MemCpy", "MemMove", "StrLen", "StrCpy", "StrNCpy", "StrCat", "StrCatN", "StrCmp", "StrTrim", "StrHash", "FileReadAll", "FileWriteAll", "ArenaAlloc", "BufferAppend", "CRC32", "UTF8Valid"} {
				items = append(items, map[string]any{"label": word, "kind": 14})
			}
			_ = writeLSP(out, lspResponse(msg.ID, items))
		case "shutdown":
			_ = writeLSP(out, lspResponse(msg.ID, nil))
		case "exit":
			return nil
		case "textDocument/didOpen":
			var p struct {
				TextDocument textDocument `json:"textDocument"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			docs[p.TextDocument.URI] = p.TextDocument.Text
			publishLSPDiagnostics(out, p.TextDocument.URI, p.TextDocument.Text)
		case "textDocument/didChange":
			var p struct {
				TextDocument struct {
					URI string `json:"uri"`
				} `json:"textDocument"`
				ContentChanges []documentChange `json:"contentChanges"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			if len(p.ContentChanges) > 0 {
				docs[p.TextDocument.URI] = p.ContentChanges[len(p.ContentChanges)-1].Text
				publishLSPDiagnostics(out, p.TextDocument.URI, docs[p.TextDocument.URI])
			}
		case "textDocument/didSave":
			var p struct {
				TextDocument struct {
					URI string `json:"uri"`
				} `json:"textDocument"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			publishLSPDiagnostics(out, p.TextDocument.URI, docs[p.TextDocument.URI])
		case "textDocument/didClose":
			var p struct {
				TextDocument struct {
					URI string `json:"uri"`
				} `json:"textDocument"`
			}
			_ = json.Unmarshal(msg.Params, &p)
			delete(docs, p.TextDocument.URI)
			_ = writeLSP(out, lspMessage{JSONRPC: "2.0", Method: "textDocument/publishDiagnostics", Params: rawJSON(publishParams{URI: p.TextDocument.URI, Diagnostics: []lspDiagnostic{}})})
		}
		if err = out.Flush(); err != nil {
			return err
		}
	}
}
func publishLSPDiagnostics(out *bufio.Writer, uri, source string) {
	dir := os.TempDir()
	if parsed, err := url.Parse(uri); err == nil && parsed.Scheme == "file" {
		if candidate := filepath.Dir(filepath.FromSlash(parsed.Path)); candidate != "" {
			if info, statErr := os.Stat(candidate); statErr == nil && info.IsDir() {
				dir = candidate
			}
		}
	}
	tmp, err := os.CreateTemp(dir, ".holycc-lsp-*.HC")
	if err != nil {
		return
	}
	name := tmp.Name()
	defer os.Remove(name)
	_, _ = tmp.WriteString(source)
	_ = tmp.Close()
	cmd := exec.Command(compilerPath(), name, "--check", "--quiet")
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	cmd.Stdout = &stderr
	err = cmd.Run()
	ds := []lspDiagnostic{}
	if err != nil {
		line := 0
		message := strings.TrimSpace(stderr.String())
		if i := strings.Index(message, "line "); i >= 0 {
			tail := message[i+5:]
			if j := strings.IndexFunc(tail, func(r rune) bool { return r < '0' || r > '9' }); j > 0 {
				line, _ = strconv.Atoi(tail[:j])
				if line > 0 {
					line--
				}
			}
		}
		ds = append(ds, lspDiagnostic{Range: lspRange{Start: lspPosition{Line: line, Character: 0}, End: lspPosition{Line: line, Character: 1}}, Severity: 1, Source: "holycc", Message: message})
	}
	_ = writeLSP(out, lspMessage{JSONRPC: "2.0", Method: "textDocument/publishDiagnostics", Params: rawJSON(publishParams{URI: uri, Diagnostics: ds})})
}

// ---------- Interactive REPL ----------
func repl(args []string) error {
	if len(args) > 0 {
		return errors.New("usage: holyccx repl")
	}
	fmt.Println("HolyCC 10 REPL — enter a complete HolyC program; :quit exits, :clear resets")
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 4096), 4*1024*1024)
	var source strings.Builder
	for {
		fmt.Print("holy> ")
		if !scanner.Scan() {
			break
		}
		line := scanner.Text()
		switch strings.TrimSpace(line) {
		case ":quit", ":q":
			return nil
		case ":clear":
			source.Reset()
			continue
		case ":help", ":h":
			fmt.Println(":help  :clear  :quit — submit a complete function/program to compile and run")
			continue
		}
		source.WriteString(line)
		source.WriteByte('\n')
		text := source.String()
		if !balancedHolyC(text) {
			continue
		}
		tmp, err := os.CreateTemp("", "holycc-repl-*.HC")
		if err != nil {
			return err
		}
		name := tmp.Name()
		_, _ = tmp.WriteString(text)
		_ = tmp.Close()
		check := exec.Command(compilerPath(), name, "--check", "--quiet")
		output, e := check.CombinedOutput()
		if e == nil {
			run := exec.Command(compilerPath(), name, "--run", "--quiet")
			run.Stdin = os.Stdin
			run.Stdout = os.Stdout
			run.Stderr = os.Stderr
			e = run.Run()
		} else {
			fmt.Fprintln(os.Stderr, string(output))
		}
		_ = os.Remove(name)
		if e != nil {
			fmt.Fprintln(os.Stderr, e)
		}
		source.Reset()
	}
	return scanner.Err()
}
func balancedHolyC(s string) bool {
	var stack []rune
	quote := rune(0)
	esc := false
	lineComment := false
	blockComment := false
	rs := []rune(s)
	for i, r := range rs {
		if lineComment {
			if r == '\n' {
				lineComment = false
			}
			continue
		}
		if blockComment {
			if r == '*' && i+1 < len(rs) && rs[i+1] == '/' {
				blockComment = false
			}
			continue
		}
		if quote != 0 {
			if esc {
				esc = false
			} else if r == '\\' {
				esc = true
			} else if r == quote {
				quote = 0
			}
			continue
		}
		if r == '/' && i+1 < len(rs) && rs[i+1] == '/' {
			lineComment = true
			continue
		}
		if r == '/' && i+1 < len(rs) && rs[i+1] == '*' {
			blockComment = true
			continue
		}
		if r == '"' || r == '\'' {
			quote = r
			continue
		}
		if r == '{' || r == '(' || r == '[' {
			stack = append(stack, r)
			continue
		}
		if r == '}' || r == ')' || r == ']' {
			if len(stack) == 0 {
				return true
			} // Let the compiler report an unmatched closer immediately.
			want := map[rune]rune{'}': '{', ')': '(', ']': '['}[r]
			if stack[len(stack)-1] != want {
				return true
			}
			stack = stack[:len(stack)-1]
		}
	}
	return len(stack) == 0 && quote == 0 && !blockComment && strings.TrimSpace(s) != ""
}

// ---------- LLVM IR bridge and JIT ----------
func emitLLVM(input string, output string) (string, error) {
	if _, err := exec.LookPath("clang"); err != nil {
		return "", errors.New("clang is required for LLVM IR emission")
	}
	_, err := runHolycc(input, "--emit-c-only", "--quiet")
	if err != nil {
		return "", err
	}
	cfile := strings.TrimSuffix(input, filepath.Ext(input)) + ".gen.c"
	if output == "" {
		output = strings.TrimSuffix(input, filepath.Ext(input)) + ".ll"
	}
	cmd := exec.Command("clang", "-S", "-emit-llvm", "-O2", cfile, "-o", output)
	data, e := cmd.CombinedOutput()
	if e != nil {
		return "", fmt.Errorf("clang LLVM emission failed: %s: %w", strings.TrimSpace(string(data)), e)
	}
	return output, nil
}
func llvmEmit(args []string) error {
	if len(args) < 1 || len(args) > 2 {
		return errors.New("usage: holyccx llvm <file.HC> [output.ll]")
	}
	out := ""
	if len(args) == 2 {
		out = args[1]
	}
	p, e := emitLLVM(args[0], out)
	if e == nil {
		fmt.Println("wrote LLVM IR:", p)
	}
	return e
}
func jit(args []string) error {
	if len(args) < 1 || len(args) > 2 {
		return errors.New("usage: holyccx jit <file.HC> [output.ll]")
	}
	out := ""
	if len(args) == 2 {
		out = args[1]
	}
	p, e := emitLLVM(args[0], out)
	if e != nil {
		return e
	}
	lli, e := exec.LookPath("lli")
	if e != nil {
		return errors.New("lli is required to execute LLVM IR; install LLVM tools (the IR file was still emitted)")
	}
	cmd := exec.Command(lli, p)
	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	cmd.Stdin = os.Stdin
	return cmd.Run()
}
func debugBuild(args []string) error {
	if len(args) < 1 {
		return errors.New("usage: holyccx debug <file.HC> [holycc flags...]")
	}
	input := args[0]
	extra := append([]string{}, args[1:]...)
	out := strings.TrimSuffix(filepath.Base(input), filepath.Ext(input)) + ".debug"
	build := append([]string{input, "-o", out, "--debug", "--keep-c"}, extra...)
	if _, e := runHolycc(build...); e != nil {
		return e
	}
	debugger := findTool("lldb")
	if debugger == "" {
		debugger = findTool("gdb")
	}
	if debugger == "" {
		return fmt.Errorf("built %s with debug symbols, but neither lldb nor gdb is installed", out)
	}
	cmd := exec.Command(debugger, out)
	cmd.Stdin = os.Stdin
	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	return cmd.Run()
}

// ---------- Minimal manifest-based package manager ----------
type packageManifest struct {
	Name         string            `json:"name"`
	Version      string            `json:"version"`
	Main         string            `json:"main"`
	Sources      []string          `json:"sources"`
	Dependencies map[string]string `json:"dependencies,omitempty"`
}

func packageCommand(args []string) error {
	if len(args) == 0 {
		return errors.New("usage: holyccx pkg <init|show|add|lock|verify|build>")
	}
	switch args[0] {
	case "init":
		name := "holycc-app"
		if len(args) > 1 {
			name = args[1]
		}
		if _, err := os.Stat("holycc.json"); err == nil {
			return errors.New("holycc.json already exists")
		}
		if err := os.MkdirAll("src", 0755); err != nil {
			return err
		}
		m := packageManifest{Name: name, Version: "0.1.0", Main: "src/main.HC", Sources: []string{"src/**/*.HC"}, Dependencies: map[string]string{}}
		if err := writeManifest(m); err != nil {
			return err
		}
		return os.WriteFile(m.Main, []byte("I32 main()\n{\n    return 0;\n}\n"), 0644)
	case "show":
		m, e := readManifest()
		if e != nil {
			return e
		}
		b, _ := json.MarshalIndent(m, "", "  ")
		fmt.Println(string(b))
		return nil
	case "add":
		if len(args) != 2 {
			return errors.New("usage: holyccx pkg add <local-path>")
		}
		m, e := readManifest()
		if e != nil {
			return e
		}
		p, e := filepath.Abs(args[1])
		if e != nil {
			return e
		}
		if _, e = os.Stat(p); e != nil {
			return e
		}
		if m.Dependencies == nil {
			m.Dependencies = map[string]string{}
		}
		m.Dependencies[filepath.Base(p)] = p
		return writeManifest(m)
	case "lock":
		m, e := readManifest()
		if e != nil {
			return e
		}
		lock, e := makePackageLock(m)
		if e != nil {
			return e
		}
		b, e := json.MarshalIndent(lock, "", "  ")
		if e != nil {
			return e
		}
		if e = os.WriteFile("holycc.lock", append(b, '\n'), 0644); e != nil {
			return e
		}
		fmt.Println("wrote holycc.lock")
		return nil
	case "verify":
		return verifyPackageLock()
	case "build":
		m, e := readManifest()
		if e != nil {
			return e
		}
		if m.Main == "" {
			return errors.New("manifest main entry is empty")
		}
		if _, e = os.Stat(m.Main); e != nil {
			return fmt.Errorf("package entry %s: %w", m.Main, e)
		}
		if _, statErr := os.Stat("holycc.lock"); statErr == nil {
			if e = verifyPackageLock(); e != nil {
				return fmt.Errorf("dependency verification: %w", e)
			}
		}
		args := []string{m.Main}
		for _, dep := range m.Dependencies {
			if info, statErr := os.Stat(dep); statErr == nil {
				includeDir := dep
				if !info.IsDir() {
					includeDir = filepath.Dir(dep)
				}
				args = append(args, "-I", includeDir)
			}
		}
		_, e = runHolycc(args...)
		return e
	default:
		return fmt.Errorf("unknown pkg command %q", args[0])
	}
}
func readManifest() (packageManifest, error) {
	var m packageManifest
	b, e := os.ReadFile("holycc.json")
	if e != nil {
		return m, e
	}
	e = json.Unmarshal(b, &m)
	return m, e
}
func writeManifest(m packageManifest) error {
	b, e := json.MarshalIndent(m, "", "  ")
	if e != nil {
		return e
	}
	return os.WriteFile("holycc.json", append(b, '\n'), 0644)
}

// ---------- LSP hover and document symbols ----------
func wordAtPosition(source string, pos lspPosition) string {
	lines := strings.Split(source, "\n")
	if pos.Line < 0 || pos.Line >= len(lines) {
		return ""
	}
	runes := []rune(lines[pos.Line])
	col := pos.Character
	if col < 0 {
		return ""
	}
	if col > len(runes) {
		col = len(runes)
	}
	isWord := func(r rune) bool {
		return r == '_' || r >= '0' && r <= '9' || r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z'
	}
	start, end := col, col
	if start == len(runes) || start < len(runes) && !isWord(runes[start]) {
		start--
	}
	for start >= 0 && isWord(runes[start]) {
		start--
	}
	for end < len(runes) && isWord(runes[end]) {
		end++
	}
	if start+1 >= end {
		return ""
	}
	return string(runes[start+1 : end])
}

func builtinHelp(name string) string {
	docs := map[string]string{
		"Print":        "`Print(format, ...)` — print formatted output using the HolyCC runtime.",
		"Malloc":       "`Malloc(size)` — allocate `size` bytes. Release the returned pointer with `Free`.",
		"Free":         "`Free(ptr)` — release memory allocated by the runtime allocation helpers.",
		"MemCpy":       "`MemCpy(dst, src, size)` — copy `size` bytes; source and destination must not overlap.",
		"MemMove":      "`MemMove(dst, src, size)` — overlap-safe byte copy.",
		"StrLen":       "`StrLen(s)` — return the length of a NUL-terminated string.",
		"StrTrim":      "`StrTrim(s)` — trim surrounding whitespace in-place and return the same buffer.",
		"StrHash":      "`StrHash(s)` — deterministic FNV-1a hash; not cryptographic.",
		"ArenaAlloc":   "`ArenaAlloc(&arena, size)` — allocate arena-owned memory; do not pass it to `Free`.",
		"BufferAppend": "`BufferAppend(&buffer, data, size)` — append bytes to a growable `HolyCCBuffer`.",
		"CRC32":        "`CRC32(data, size)` — compute IEEE CRC-32; this is an integrity checksum, not a cryptographic hash.",
		"UTF8Valid":    "`UTF8Valid(data, size)` — validate a UTF-8 byte sequence.",
	}
	return docs[name]
}

func documentSymbols(source string) []map[string]any {
	// The current frontend does not expose a serialized AST to the companion LSP.
	// This conservative scanner reports function-like declarations only.
	lines := strings.Split(source, "\n")
	out := []map[string]any{}
	for i, line := range lines {
		trim := strings.TrimSpace(line)
		if trim == "" || strings.HasPrefix(trim, "//") || strings.HasPrefix(trim, "#") {
			continue
		}
		open := strings.Index(trim, "(")
		close := strings.Index(trim, ")")
		if open <= 0 || close < open {
			continue
		}
		prefix := strings.Fields(trim[:open])
		if len(prefix) < 2 {
			continue
		}
		if prefix[0] == "return" || prefix[0] == "if" || prefix[0] == "while" || prefix[0] == "for" || prefix[0] == "switch" {
			continue
		}
		name := strings.TrimSpace(prefix[len(prefix)-1])
		if name == "if" || name == "while" || name == "for" || name == "switch" || strings.ContainsAny(name, "*[]") {
			continue
		}
		if !isIdentifier(name) {
			continue
		}
		out = append(out, map[string]any{"name": name, "kind": 12, "range": map[string]any{"start": map[string]int{"line": i, "character": 0}, "end": map[string]int{"line": i, "character": len([]rune(line))}}, "selectionRange": map[string]any{"start": map[string]int{"line": i, "character": strings.Index(line, name)}, "end": map[string]int{"line": i, "character": strings.Index(line, name) + len([]rune(name))}}})
	}
	return out
}

func isIdentifier(s string) bool {
	if s == "" {
		return false
	}
	for i, r := range s {
		if !(r == '_' || r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || i > 0 && r >= '0' && r <= '9') {
			return false
		}
	}
	return true
}

// ---------- Reproducible local dependency lock ----------
type packageLock struct {
	LockVersion  int                         `json:"lock_version"`
	Name         string                      `json:"name"`
	Version      string                      `json:"version"`
	Dependencies map[string]lockedDependency `json:"dependencies"`
}
type lockedDependency struct {
	Path   string `json:"path"`
	SHA256 string `json:"sha256"`
}

func hashPath(root string) (string, error) {
	info, err := os.Lstat(root)
	if err != nil {
		return "", err
	}
	if info.Mode()&os.ModeSymlink != 0 {
		return "", fmt.Errorf("dependency path %s is a symlink; refusing to hash it", root)
	}
	h := sha256.New()
	writeFile := func(path, rel string) error {
		st, e := os.Lstat(path)
		if e != nil {
			return e
		}
		if !st.Mode().IsRegular() {
			return fmt.Errorf("unsupported dependency entry %s", path)
		}
		b, e := os.ReadFile(path)
		if e != nil {
			return e
		}
		_, _ = io.WriteString(h, rel)
		_, _ = h.Write([]byte{0})
		_, _ = h.Write(b)
		_, _ = h.Write([]byte{0})
		return nil
	}
	if info.Mode().IsRegular() {
		if err := writeFile(root, filepath.Base(root)); err != nil {
			return "", err
		}
	} else if info.IsDir() {
		var files []string
		err = filepath.WalkDir(root, func(path string, d os.DirEntry, walkErr error) error {
			if walkErr != nil {
				return walkErr
			}
			if d.Type()&os.ModeSymlink != 0 {
				return fmt.Errorf("symlink in dependency: %s", path)
			}
			if d.IsDir() {
				return nil
			}
			if !d.Type().IsRegular() {
				return fmt.Errorf("unsupported dependency entry %s", path)
			}
			files = append(files, path)
			return nil
		})
		if err != nil {
			return "", err
		}
		sort.Strings(files)
		for _, path := range files {
			rel, _ := filepath.Rel(root, path)
			if err := writeFile(path, filepath.ToSlash(rel)); err != nil {
				return "", err
			}
		}
	} else {
		return "", fmt.Errorf("dependency %s is neither a file nor directory", root)
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}

func makePackageLock(m packageManifest) (packageLock, error) {
	lock := packageLock{LockVersion: 1, Name: m.Name, Version: m.Version, Dependencies: map[string]lockedDependency{}}
	keys := make([]string, 0, len(m.Dependencies))
	for name := range m.Dependencies {
		keys = append(keys, name)
	}
	sort.Strings(keys)
	for _, name := range keys {
		path, err := filepath.Abs(m.Dependencies[name])
		if err != nil {
			return lock, err
		}
		digest, err := hashPath(path)
		if err != nil {
			return lock, fmt.Errorf("dependency %s: %w", name, err)
		}
		lock.Dependencies[name] = lockedDependency{Path: path, SHA256: digest}
	}
	return lock, nil
}

func verifyPackageLock() error {
	m, err := readManifest()
	if err != nil {
		return err
	}
	b, err := os.ReadFile("holycc.lock")
	if err != nil {
		return err
	}
	var lock packageLock
	if err = json.Unmarshal(b, &lock); err != nil {
		return fmt.Errorf("invalid holycc.lock: %w", err)
	}
	if lock.LockVersion != 1 || lock.Name != m.Name || lock.Version != m.Version {
		return errors.New("holycc.lock does not match holycc.json; run holyccx pkg lock")
	}
	if len(lock.Dependencies) != len(m.Dependencies) {
		return errors.New("dependency set changed; run holyccx pkg lock")
	}
	for name, path := range m.Dependencies {
		entry, ok := lock.Dependencies[name]
		if !ok {
			return fmt.Errorf("dependency %s missing from lock file", name)
		}
		abs, e := filepath.Abs(path)
		if e != nil {
			return e
		}
		if filepath.Clean(abs) != filepath.Clean(entry.Path) {
			return fmt.Errorf("dependency %s path changed; run holyccx pkg lock", name)
		}
		digest, e := hashPath(abs)
		if e != nil {
			return fmt.Errorf("dependency %s: %w", name, e)
		}
		if digest != entry.SHA256 {
			return fmt.Errorf("dependency %s content changed; run holyccx pkg lock", name)
		}
	}
	fmt.Println("dependency lock verified")
	return nil
}
