#!/usr/bin/env ruby
# HolyCC polyglot orchestration entry point.
require 'optparse'
require 'open3'
require 'json'
require 'time'
ROOT = File.expand_path('../..', __dir__)

def run(label, *cmd, chdir: ROOT)
  puts "\n== #{label} =="
  puts "$ #{cmd.join(' ')}"
  ok = system(*cmd, chdir: chdir)
  raise "#{label} failed (exit #{$?.exitstatus || 1})" unless ok
end

def tool(name)
  ENV.fetch(name.upcase, name)
end

command = ARGV.shift || 'doctor'
case command
when 'doctor'
  %w[ruby php java javac perl bash go python3 node tsc gcc clang cargo rustc].each do |name|
    path = ENV['PATH'].to_s.split(File::PATH_SEPARATOR).map { |p| File.join(p, name) }.find { |p| File.executable?(p) }
    puts format('%-8s %s', name, path || 'missing')
  end
when 'validate'
  run('C runtime + Python validation', tool('python3'), 'tools/validate.py')
  run('Go workbench tests', tool('go'), 'test', './...', chdir: File.join(ROOT, 'tools/workbench'))
  run('Perl source metrics smoke test', tool('perl'), 'tools/metrics/holyc_metrics.pl', 'examples/hello.HC')
  run('Java source inspector smoke test', tool('java'), 'tools/inspector/HolyCCInspector.java', 'examples/hello.HC')
  run('PHP report validation', tool('php'), 'tools/report_check.php', 'examples/build-report.sample.json')
  run('SQLite schema round-trip', tool('python3'), 'tools/telemetry/check_schema.py')
  run('Bash script syntax', tool('bash'), '-n', 'scripts/holycc-env.sh')
  run('PHP syntax', tool('php'), '-l', 'tools/report_check.php')
  run('TypeScript strict typecheck', tool('tsc'), '--noEmit', '--target', 'ES2020', '--strict', 'studio/src/main.ts')
when 'metrics'
  file = ARGV.shift or abort 'usage: ruby tools/orchestrator/holycc.rb metrics FILE.HC'
  run('HolyC metrics', tool('perl'), 'tools/metrics/holyc_metrics.pl', file)
when 'inspect'
  file = ARGV.shift or abort 'usage: ruby tools/orchestrator/holycc.rb inspect FILE.HC'
  run('HolyC source inspection', tool('java'), 'tools/inspector/HolyCCInspector.java', file)
else
  abort "unknown command #{command.inspect}; use doctor, validate, metrics, or inspect"
end
