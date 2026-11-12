using System.Globalization;
using System.Text;
using System.Text.Json;

namespace LlamaLauncher;

// Basalt is a separate server and uses a converted model pack, while the profile's GGUF remains the identity.
public static class Basalt
{
    public const string Runtime = "Basalt";
    public static string Python(string root) => Path.Combine(root, ".venv", "Scripts", "python.exe");
    public static string Engine(string root) => Path.Combine(root, "bin", "basalt.exe");
    public static bool ModelLoaded(JsonElement entry) => entry.TryGetProperty("status", out var status)
        && status.ValueKind == JsonValueKind.Object && status.TryGetProperty("value", out var state)
        && state.ValueKind == JsonValueKind.String && state.GetString() == "loaded";
    public static string? Problem(string root, string pack, ModelInfo? model)
    {
        if (model == null || !model.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase))
            return "Basalt is available for Qwen3.8 Flash-Next profiles.";
        if (!File.Exists(Python(root)) || !File.Exists(Engine(root)) || !File.Exists(Path.Combine(root, "serve", "server.py")))
            return "Choose an installed Basalt folder with its Python environment under Advanced.";
        if (!File.Exists(pack)) return "Choose a converted .basalt pack for this model under Advanced.";
        try
        {
            using var stream = File.OpenRead(pack);
            using var reader = new BinaryReader(stream, Encoding.ASCII);
            if (Encoding.ASCII.GetString(reader.ReadBytes(8)) != "BASALTMF" || reader.ReadUInt32() != 2)
                return "The selected file is not a Basalt model pack.";
            uint count = reader.ReadUInt32();
            ulong total = reader.ReadUInt64();
            if (count > 511 || total != (ulong)stream.Length) return "The Basalt pack is incomplete or has an invalid header.";
            stream.Position = 64;
            var sections = new HashSet<string>(StringComparer.Ordinal);
            for (uint i = 0; i < count; i++)
            {
                string name = Encoding.ASCII.GetString(reader.ReadBytes(64)).TrimEnd('\0');
                ulong offset = reader.ReadUInt64(), size = reader.ReadUInt64();
                if (offset > total || size > total - offset) return "The Basalt pack has an invalid section.";
                sections.Add(name);
                stream.Position += 48;
            }
            if (!sections.Contains("vision/mmproj")) return "The Basalt pack has no image projector. Convert it with --mmproj.";
            if (!new[] { "mtp/dense", "mtp/dense.index", "mtp/experts" }.All(sections.Contains))
                return "The Basalt pack has no complete MTP drafter. Convert it with --mtp-source.";
        }
        catch (IOException ex) { return "Cannot read Basalt pack: " + ex.Message; }
        catch (UnauthorizedAccessException ex) { return "Cannot read Basalt pack: " + ex.Message; }
        return null;
    }
    public static List<string> Arguments(Settings s, Profile p)
    {
        string k = p.Options.S("CacheK", "Q8_0"), v = p.Options.S("CacheV", "Q8_0");
        string kv = k.Equals("F16", StringComparison.OrdinalIgnoreCase) || v.Equals("F16", StringComparison.OrdinalIgnoreCase)
            ? "fp16" : PolyStrata.KvFor(k, v).Kv;
        return new() { "-m", "serve.server", "--engine-bin", Engine(s.BasaltRoot), "--model", p.BasaltPack,
            "--alias", p.Alias, "--host", "127.0.0.1", "--port", s.Port.ToString(CultureInfo.InvariantCulture),
            "--api-key", s.ApiKey, "--gpu", "0", "--vision", "dynamic", "--max-context",
            p.Options.I("ContextSize").ToString(CultureInfo.InvariantCulture), "--kv", kv, "--spec", "8",
            "--parallel", Math.Clamp(p.Options.I("PolyParallelSlots", 1), 1, 8).ToString(CultureInfo.InvariantCulture) };
    }
}
