#!/usr/bin/env perl
use strict;
use warnings;
my $file = shift or die "usage: perl holyc_metrics.pl FILE.HC\n";
open my $fh, '<', $file or die "cannot open $file: $!\n";
my ($lines, $blank, $comments, $imports, $functions, $classes, $unions) = (0,0,0,0,0,0,0);
my $source = do { local $/; <$fh> };
for my $line (split /(?<=\n)/, $source) {
  $lines++;
  $blank++ if $line =~ /^\s*$/;
  $comments++ if $line =~ /^\s*(?:\/\/|\/\*|\*)/;
  $imports++ if $line =~ /^\s*import\s+["']/;
  $classes++ if $line =~ /^\s*class\s+\w+/;
  $unions++ if $line =~ /^\s*union\s+\w+/;
}
close $fh;
$functions = () = $source =~ /(?:^|\n)\s*(?:U0|I[0-9]+|U[0-9]+|F64|Bool|void|int|char)\s+\w+\s*\([^;]*?\)\s*\{/g;
my $code = $lines - $blank - $comments;
printf "file: %s\nlines: %d\ncode_lines: %d\nblank_lines: %d\ncomment_lines: %d\nimports: %d\nfunctions: %d\nclasses: %d\nunions: %d\n", $file, $lines, $code, $blank, $comments, $imports, $functions, $classes, $unions;
