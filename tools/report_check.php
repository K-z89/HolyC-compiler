<?php
// Validate a HolyCC JSON build report without external PHP packages.
if ($argc !== 2) { fwrite(STDERR, "usage: php tools/report_check.php REPORT.json\n"); exit(2); }
$raw = file_get_contents($argv[1]);
if ($raw === false) { fwrite(STDERR, "cannot read report\n"); exit(1); }
$data = json_decode($raw, true);
if (!is_array($data) || json_last_error() !== JSON_ERROR_NONE) { fwrite(STDERR, "invalid JSON: " . json_last_error_msg() . "\n"); exit(1); }
$required = ['tool', 'version', 'os', 'arch', 'generated_at'];
foreach ($required as $key) {
    if (!array_key_exists($key, $data)) { fwrite(STDERR, "missing required field: $key\n"); exit(1); }
}
$results = $data['results'] ?? [];
if (!is_array($results)) { fwrite(STDERR, "results must be an array\n"); exit(1); }
$failed = 0;
foreach ($results as $index => $result) {
    if (!is_array($result) || !isset($result['status'])) { fwrite(STDERR, "invalid result at index $index\n"); exit(1); }
    if ($result['status'] !== 'ok') $failed++;
}
printf("valid report: %s %s | %d result(s) | %d failed\n", $data['tool'], $data['version'], count($results), $failed);
exit($failed === 0 ? 0 : 1);
