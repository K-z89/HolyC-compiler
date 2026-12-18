// holyccx is a dependency-free Go companion CLI for the HolyCC toolchain.
package main

import (
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"time"
)

type checkResult struct {
	File       string  `json:"file"`
	Status     string  `json:"status"`
	DurationMS float64 `json:"duration_ms"`
	Error      string  `json:"error,omitempty"`
}
type report struct {
	Tool        string        `json:"tool"`
	Version     string        `json:"version"`
	OS          string        `json:"os"`
	Arch        string        `json:"arch"`
	GeneratedAt string        `json:"generated_at"`
	Results     []checkResult `json:"results,omitempty"`
}

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "holyccx:", err)
		os.Exit(1)
	}
}
func run(args []string) error {
	if len(args) == 0 {
		return errors.New("usage: holyccx <version|doctor|check|build|bench|lsp|repl|llvm|jit|debug|pkg> [options]")
	}
	switch args[0] {
	case "version":
		if len(args) != 1 {
			return errors.New("usage: holyccx version")
		}
		fmt.Println("holyccx " + version)
		return nil
	case "doctor":
		return doctor(args[1:])
	case "check":
		return check(args[1:])
	case "build":
		return build(args[1:])
	case "bench":
		return bench(args[1:])
	case "lsp":
		return lsp(args[1:])
	case "repl":
		return repl(args[1:])
	case "llvm":
		return llvmEmit(args[1:])
	case "jit":
		return jit(args[1:])
	case "debug":
		return debugBuild(args[1:])
	case "pkg":
		return packageCommand(args[1:])
	default:
		return fmt.Errorf("unknown command %q", args[0])
	}
}
func findTool(name string) string { p, _ := exec.LookPath(name); return p }
func doctor(args []string) error {
	fs := flag.NewFlagSet("doctor", flag.ContinueOnError)
	holycc := fs.String("holycc", "holycc", "path to HolyCC binary")
	_ = fs.Parse(args)
	tools := []string{"cc", "gcc", "clang", "cargo", "rustc", "go", "python3", "node", "zig", "lli", "opt", "lldb", "gdb", "ruby", "java", "perl", "php", "sqlite3", "tsc"}
	fmt.Printf("HolyCC Workbench | %s/%s\n", runtime.GOOS, runtime.GOARCH)
	for _, t := range tools {
		p := findTool(t)
		if p == "" {
			fmt.Printf("  %-8s missing\n", t)
		} else {
			fmt.Printf("  %-8s %s\n", t, p)
		}
	}
	if p := findTool(*holycc); p == "" {
		fmt.Printf("  %-8s missing (build Rust compiler first)\n", "holycc")
	} else {
		fmt.Printf("  %-8s %s\n", "holycc", p)
	}
	return nil
}
func compilerPath() string {
	if p := os.Getenv("HOLYCC"); p != "" {
		return p
	}
	return "holycc"
}
func runHolycc(args ...string) (time.Duration, error) {
	start := time.Now()
	cmd := exec.Command(compilerPath(), args...)
	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	err := cmd.Run()
	return time.Since(start), err
}
func check(args []string) error {
	if len(args) < 1 {
		return errors.New("usage: holyccx check <file.HC> [more files...] ")
	}
	var failures []string
	for _, file := range args {
		d, err := runHolycc(file, "--check")
		status := "ok"
		msg := ""
		if err != nil {
			status = "failed"
			msg = err.Error()
			failures = append(failures, file)
		}
		fmt.Printf("[%s] %s (%.2f ms)\n", strings.ToUpper(status), file, float64(d.Microseconds())/1000)
		if msg != "" {
			fmt.Fprintln(os.Stderr, msg)
		}
	}
	if len(failures) > 0 {
		return fmt.Errorf("%d file(s) failed validation", len(failures))
	}
	return nil
}
func build(args []string) error {
	if len(args) < 1 {
		return errors.New("usage: holyccx build <file.HC> [holycc flags...] ")
	}
	_, err := runHolycc(args...)
	return err
}
func bench(args []string) error {
	fs := flag.NewFlagSet("bench", flag.ContinueOnError)
	count := fs.Int("n", 5, "number of build iterations")
	output := fs.String("json", "", "optional JSON report path")
	_ = fs.Parse(args)
	rest := fs.Args()
	if len(rest) < 1 {
		return errors.New("usage: holyccx bench [-n 5] [-json report.json] <file.HC> [holycc flags...]")
	}
	if *count < 1 || *count > 100 {
		return errors.New("-n must be between 1 and 100")
	}
	results := make([]checkResult, 0, *count)
	for i := 0; i < *count; i++ {
		d, err := runHolycc(rest...)
		r := checkResult{File: rest[0], Status: "ok", DurationMS: float64(d.Microseconds()) / 1000}
		if err != nil {
			r.Status = "failed"
			r.Error = err.Error()
			results = append(results, r)
			return err
		}
		results = append(results, r)
		fmt.Printf("run %02d: %.2f ms\n", i+1, r.DurationMS)
	}
	total := 0.0
	for _, r := range results {
		total += r.DurationMS
	}
	avg := total / float64(len(results))
	fmt.Printf("average build wall time: %.2f ms (%d runs)\n", avg, len(results))
	if *output != "" {
		rep := report{Tool: "holyccx", Version: version, OS: runtime.GOOS, Arch: runtime.GOARCH, GeneratedAt: time.Now().UTC().Format(time.RFC3339), Results: results}
		data, err := json.MarshalIndent(rep, "", "  ")
		if err != nil {
			return err
		}
		if err = os.WriteFile(filepath.Clean(*output), append(data, '\n'), 0644); err != nil {
			return err
		}
		fmt.Println("wrote", *output)
	}
	return nil
}
