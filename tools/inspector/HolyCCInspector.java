import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Dependency-free lexical overview of a HolyC source file (not a parser). */
public final class HolyCCInspector {
    private static final Pattern IDENT = Pattern.compile("\\b[A-Za-z_][A-Za-z0-9_]*\\b");
    private static final Pattern IMPORT = Pattern.compile("(?m)^\\s*import\\s+[\\\"']([^\\\"']+)[\\\"']");
    private static final Pattern FUNCTION = Pattern.compile("(?m)^\\s*(?:U0|I[0-9]+|U[0-9]+|F64|Bool|void|int|char)\\s+([A-Za-z_]\\w*)\\s*\\([^;]*\\)\\s*\\{");
    public static void main(String[] args) throws IOException {
        if (args.length != 1) { System.err.println("usage: java HolyCCInspector.java FILE.HC"); System.exit(2); }
        Path path = Path.of(args[0]);
        String source = Files.readString(path);
        Matcher ids = IDENT.matcher(source), imports = IMPORT.matcher(source), funcs = FUNCTION.matcher(source);
        int identifiers = 0, importCount = 0, functionCount = 0;
        while (ids.find()) identifiers++;
        while (imports.find()) importCount++;
        StringBuilder names = new StringBuilder();
        while (funcs.find()) { if (names.length() > 0) names.append(", "); names.append(funcs.group(1)); functionCount++; }
        System.out.println("HolyCC Inspector (heuristic source scan)");
        System.out.println("file=" + path);
        System.out.println("bytes=" + Files.size(path));
        System.out.println("lines=" + source.lines().count());
        System.out.println("identifiers=" + identifiers);
        System.out.println("imports=" + importCount);
        System.out.println("functions=" + functionCount);
        System.out.println("function_names=" + names);
        System.out.println("note=metrics are lexical estimates, not compiler diagnostics");
    }
}
