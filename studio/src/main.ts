/** Minimal TypeScript view-model for HolyCC JSON reports. No runtime dependency. */
export interface BuildResult {
  file: string;
  status: "ok" | "failed";
  duration_ms: number;
  error?: string;
}
export interface BuildReport {
  tool: string;
  version: string;
  os: string;
  arch: string;
  generated_at: string;
  results?: BuildResult[];
}

export function summarize(report: BuildReport): string {
  const results = report.results ?? [];
  const passed = results.filter((item) => item.status === "ok").length;
  const failed = results.length - passed;
  return `${passed} passed · ${failed} failed · ${report.os}/${report.arch}`;
}

export function renderReport(report: BuildReport, root: HTMLElement): void {
  const heading = document.createElement("h2");
  heading.textContent = `HolyCC ${report.version}`;
  const summary = document.createElement("p");
  summary.textContent = summarize(report);
  const list = document.createElement("ul");
  for (const result of report.results ?? []) {
    const item = document.createElement("li");
    item.textContent = `${result.status.toUpperCase()} — ${result.file} (${result.duration_ms.toFixed(2)} ms)`;
    item.dataset.status = result.status;
    list.append(item);
  }
  root.replaceChildren(heading, summary, list);
}
