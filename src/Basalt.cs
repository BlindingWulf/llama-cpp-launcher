using System.Globalization;
using System.Text;
using System.Text.Json;

namespace LlamaLauncher;

// Basalt is a separate server and uses a converted model pack, while the profile's GGUF remains the identity.
public static class Basalt
{
    public const string Runtime = "Basalt";
    public const string Repository = "jesdga95/basalt";
    public sealed record Installed(string Version, bool Custom, string Build);
    public sealed record Release(string Tag, string Url);

    // The installed Basalt version. A hand-built or hotfixed binary records its base release in bin\*HOTFIX*.json;
    // a stock release embeds "engine=X.Y.Z" in basalt.exe. Returns null when neither is found.
    public static Installed? InstalledVersion(string root)
    {
        string bin = Path.Combine(root, "bin");
        if (!Directory.Exists(bin))
            return null;
        foreach (var file in Directory.EnumerateFiles(bin, "*HOTFIX*.json"))
            try
            {
                using var doc = JsonDocument.Parse(File.ReadAllText(file));
                if (doc.RootElement.TryGetProperty("base_release", out var baseRelease) && baseRelease.GetString() is string tag && tag.Length > 0)
                    return new Installed(tag.TrimStart('v'), true, doc.RootElement.TryGetProperty("version", out var v) ? v.GetString() ?? "" : "");
            }
            catch (Exception ex) when (ex is IOException or JsonException or UnauthorizedAccessException) { }
        string exe = Engine(root);
        if (!File.Exists(exe))
            return null;
        try
        {
            var bytes = File.ReadAllBytes(exe);
            var marker = Encoding.ASCII.GetBytes("engine=");
            int at = bytes.AsSpan().IndexOf(marker);
            if (at >= 0)
            {
                int start = at + marker.Length, end = start;
                while (end < bytes.Length && end - start < 24 && (bytes[end] == (byte)'.' || (bytes[end] >= (byte)'0' && bytes[end] <= (byte)'9')))
                    end++;
                string version = Encoding.ASCII.GetString(bytes, start, end - start).Trim('.');
                if (System.Text.RegularExpressions.Regex.IsMatch(version, @"^\d+(\.\d+){1,3}$"))
                    return new Installed(version, false, "");
            }
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        return null;
    }

    public static async Task<Release> LatestRelease()
    {
        using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
        http.DefaultRequestHeaders.UserAgent.ParseAdd("LlamaLauncher");
        http.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        using var doc = JsonDocument.Parse(await http.GetStringAsync($"https://api.github.com/repos/{Repository}/releases/latest"));
        string tag = doc.RootElement.GetProperty("tag_name").GetString() ?? "";
        string url = doc.RootElement.TryGetProperty("html_url", out var html) ? html.GetString() ?? "" : "";
        if (!System.Text.RegularExpressions.Regex.IsMatch(tag, @"^v?[\w.\-]+$") || !url.StartsWith("https://github.com/" + Repository + "/", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("GitHub returned an unexpected Basalt release.");
        return new Release(tag, url);
    }

    public static bool IsNewer(string tag, string installed) =>
        Version.TryParse(tag.TrimStart('v').Split('-', '+')[0], out var latest) && Version.TryParse(installed.Split('-', '+')[0], out var current) && latest > current;
    public static string Python(string root) => Path.Combine(root, ".venv", "Scripts", "python.exe");
    public static string Engine(string root) => Path.Combine(root, "bin", "basalt.exe");
    // Basalt 0.6 reports a model "loaded" once its weights are in, while the engine still captures its decode graphs
    // and plans the elastic KV (about 30 s for Flash-Next under load). A request in that window fails with "the KV pool
    // has no room for this prompt". A one-token request, retried until it is answered, keeps apps' first requests
    // after that window.
    public static async Task<bool> EngineAnswers(int port, string apiKey, string alias)
    {
        using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(60) };
        http.DefaultRequestHeaders.Authorization = new System.Net.Http.Headers.AuthenticationHeaderValue("Bearer", apiKey);
        string body = JsonSerializer.Serialize(new
        {
            model = alias, max_tokens = 1, temperature = 0, reasoning_effort = "none",
            messages = new[] { new { role = "user", content = "Reply with OK." } }
        });
        try
        {
            using var response = await http.PostAsync($"http://127.0.0.1:{port}/v1/chat/completions",
                new StringContent(body, Encoding.UTF8, "application/json"));
            return response.IsSuccessStatusCode;
        }
        catch (HttpRequestException) { return false; }
        catch (TaskCanceledException) { return false; }
    }
    public static bool ModelLoaded(JsonElement entry) => entry.TryGetProperty("status", out var status)
        && status.ValueKind == JsonValueKind.Object && status.TryGetProperty("value", out var state)
        && state.ValueKind == JsonValueKind.String && state.GetString() == "loaded";
    static readonly System.Collections.Concurrent.ConcurrentDictionary<string, (DateTime Written, string Text)> sources = new();
    // A text file of the install, kept until it changes: the window asks on every estimate refresh.
    static string Source(string root, params string[] relative)
    {
        string path = Path.Combine(relative.Prepend(root).ToArray());
        try
        {
            var written = File.GetLastWriteTimeUtc(path);
            if (sources.TryGetValue(path, out var known) && known.Written == written) return known.Text;
            string text = File.ReadAllText(path);
            sources[path] = (written, text);
            return text;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException) { return ""; }
    }
    // Whether this install runs an architecture: its server refuses one that serve/models/__init__.py does not name, so
    // that list is read instead of kept here, and a model family a later Basalt adds works without a launcher update.
    public static bool Supports(string root, string architecture)
    {
        if (string.IsNullOrWhiteSpace(architecture)) return false;
        string registry = Source(root, "serve", "models", "__init__.py");
        return registry.Length == 0 ? architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase)
            : registry.Contains("\"" + architecture + "\"", StringComparison.Ordinal);
    }
    // Basalt 0.8 moved its flags into this table and, in the same release, began to read version 3 packs and dropped
    // the q4_0 KV format.
    static bool HasFlagTable(string root) => Source(root, "data", "flags.toml").Length > 0;
    public static string? InstallProblem(string root) =>
        !File.Exists(Python(root)) || !File.Exists(Engine(root)) || !File.Exists(Path.Combine(root, "serve", "server.py"))
            ? "Choose an installed Basalt folder with its Python environment on the Engines page." : null;
    public static string? Problem(string root, string pack, ModelInfo? model)
    {
        if (model == null) return "Select a model first.";
        if (InstallProblem(root) is string install) return install;
        if (!Supports(root, model.Architecture))
            return $"The installed Basalt does not run the {model.Architecture} architecture. Update Basalt, or use another engine for this model.";
        if (!File.Exists(pack)) return "Choose a converted .basalt pack for this model on the Model page.";
        try
        {
            var header = BasaltPack.Read(pack);
            if (header.Version >= 3 && !HasFlagTable(root))
                return "This Basalt pack needs Basalt 0.8 or newer. Update Basalt.";
        }
        catch (InvalidDataException ex) { return ex.Message; }
        catch (IOException ex) { return "Cannot read Basalt pack: " + ex.Message; }
        catch (UnauthorizedAccessException ex) { return "Cannot read Basalt pack: " + ex.Message; }
        return null;
    }
    // Basalt 0.12 added host KV. Mistral also supports parallel requests on recent builds. Check the installed flag declarations
    // so an older server or a custom build keeps its original launch options.
    static string EngineFlag(string root, string name, string field = "flag")
    {
        string table = Source(root, "data", "flags.toml");
        int start = table.IndexOf(name + "." + field + " =", StringComparison.Ordinal);
        if (start < 0) return "";
        int end = table.IndexOf('\n', start);
        return table[start..(end < 0 ? table.Length : end)];
    }

    public static bool SupportsHostKv(string root, string architecture)
    {
        if (architecture is not ("mistral5" or "museglimmer")) return false;
        string flag = EngineFlag(root, "kv-resident");
        return flag.Contains("host") && flag.Contains("\"" + architecture + "\"");
    }

    public static bool SupportsSlots(string root, string architecture)
    {
        if (architecture is "ernie55" or "glm5next" or "glm5-next") return false;
        if (architecture != "mistral5") return true;
        string flag = EngineFlag(root, "max-running");
        return flag.Contains("except") && !flag.Contains("mistral5");
    }

    // KV formats, preferred first for F16. Basalt
    // refuses to start with another model's format. An architecture that is not listed gets no --kv and so its own default.
    static readonly Dictionary<string, string[]> KvFormats = new(StringComparer.OrdinalIgnoreCase)
    {
        ["qwen4exp"] = new[] { "fp16", "int8", "k8v4", "nvfp4" },
        ["qwen35"] = new[] { "fp16", "int8", "nvfp4" },
        ["qwen35moe"] = new[] { "fp16", "int8", "nvfp4" },
        ["deepseek41"] = new[] { "fp16", "fp8" },
        ["hy4flash"] = new[] { "fp16", "fp8" },
        ["hy_v4_flash"] = new[] { "fp16", "fp8" },
        ["inkling2"] = new[] { "fp16", "int8", "fp8", "nvfp4" },
        ["ernie55"] = new[] { "fp16", "fp8" },
        ["gemma4"] = new[] { "fp16", "fp8" },
        ["mistral5"] = new[] { "fp8", "int8" },
        ["museglimmer"] = new[] { "fp16", "int8", "fp8", "nvfp4" }
    };
    // The launcher's K/V choice as this model's nearest format: the exact one, else the smallest that is at least as
    // precise, else the model's most precise.
    public static string? KvFor(string root, string architecture, string cacheK, string cacheV)
    {
        static bool Full(string type) => type.ToUpperInvariant() is "F16" or "BF16" or "F32";
        bool f16 = Full(cacheK) || Full(cacheV);
        string wanted = f16 ? "fp16" : PolyStrata.KvFor(cacheK, cacheV).Kv;
        if (!HasFlagTable(root) && architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase))
            return wanted;
        if (!KvFormats.TryGetValue(architecture, out var formats)) return null;
        if (wanted == "q4_0") wanted = "nvfp4";
        if (architecture == "gemma4" && wanted == "nvfp4" && EngineFlag(root, "kv", "doc").Contains("Gemma 4: `fp16`, `fp8`, `nvfp4`"))
            return "nvfp4";
        if (formats.Contains(wanted)) return wanted;
        static int Rank(string kv) => kv switch { "fp16" => 3, "int8" or "fp8" => 2, "k8v4" => 1, _ => 0 };
        return formats.LastOrDefault(kv => Rank(kv) >= Rank(wanted)) ?? formats[0];
    }
    // Basalt 0.5+ serves qwen4exp packs (Flash-Next, Qwen4) from an elastic KV pool: its server sets their slot count
    // with --max-running and refuses --parallel above 1, while 0.3.x servers only know --parallel. Read from the install's
    // own server source or flag table, as llama-server's flags are read from what it advertises.
    public static bool SlotsFromKvPool(string root)
    {
        return Source(root, "serve", "config.py").Contains("\"--max-running\"", StringComparison.Ordinal)
            || Source(root, "data", "flags.toml").Contains("max-running.flag", StringComparison.Ordinal);
    }

    // Basalt reads the n-gram (PLE) table by row from the pack on the SSD unless told to lock it in RAM. A table that is
    // small next to the RAM (Qwen4-35B-A3B's, about 11-21 GiB) goes to RAM, taking the SSD out of every token; a large
    // one (Flash-Next's, tens of GiB) stays on the SSD so the RAM keeps room for the experts that spill there. Sized at
    // Q8_0 (34 bytes per 32 values), the largest row form a pack holds.
    public const double PleRamShare = 0.25;
    public static bool PleInRam(ModelInfo? model, double ramGiB) =>
        model is { HasPle: true, PleParameters: > 0 } && ramGiB > 0
        && model.PleParameters * (34d / 32d) / 1073741824d <= ramGiB * PleRamShare;

    public static List<string> Arguments(Settings s, Profile p, ModelInfo? model = null, double ramGiB = 0)
    {
        string architecture = model?.Architecture ?? "qwen4exp";
        bool flashNextFamily = architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase);
        BasaltPack? pack = null;
        try { pack = BasaltPack.Read(p.BasaltPack); }
        catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or ArgumentException) { } // Problem() reports it
        int slots = SupportsSlots(s.BasaltRoot, architecture) ? Math.Clamp(p.Options.I("PolyParallelSlots", 1), 1, 8) : 1;
        var args = new List<string> { "-m", "serve.server", "--engine-bin", Engine(s.BasaltRoot), "--model", p.BasaltPack,
            "--alias", p.Alias, "--host", "127.0.0.1", "--port", s.Port.ToString(CultureInfo.InvariantCulture),
            "--api-key", s.ApiKey, "--gpu", "0",
            // Basalt refuses to start with image input on for a pack that has no image encoder.
            "--vision", pack?.HasVision(model) == false ? "off" : "dynamic", "--max-context",
            p.Options.I("ContextSize").ToString(CultureInfo.InvariantCulture),
            // Agents such as Qwen Code send a large prompt (about 45k tokens) and ask for max_tokens up to the whole
            // window; Basalt refuses a request whose prompt plus max_tokens exceeds the context unless it may shorten
            // max_tokens to the room left.
            "--fit-max-tokens",
            // Park long conversations (8,192+ tokens) on disk when another request takes the slot, and read them
            // back instead of re-reading the whole prompt. Apps such as Qwen Code send side requests (memory,
            // titles) between turns; without this each one forced a full re-read of a 50-75k token context
            // (7-40 s to first token). The disk tier, in Basalt's model cache folder, leaves the RAM the expert
            // weights need untouched, keeps 4 GiB of the drive free, and also survives a restart.
            "--conversation-cache-disk-mib", ConversationCacheDiskMib.ToString(CultureInfo.InvariantCulture),
            // Basalt sizes its expert cache to the VRAM free at start, minus this reserve (its default is 700 MiB). A card
            // that also drives the display or a game sees other programs take VRAM after that; a larger reserve leaves
            // them and Basalt's elastic KV room (PolyStrata needs a raised reserve on such a card too). Decode speed was
            // unchanged in a Flash-Next run with it.
            "--vram-reserve-mib", VramReserveMib.ToString(CultureInfo.InvariantCulture) };
        if (KvFor(s.BasaltRoot, architecture, p.Options.S("CacheK", "Q8_0"), p.Options.S("CacheV", "Q8_0")) is string kv)
            args.AddRange(new[] { "--kv", kv });
        if (p.Options.B("BasaltHostKv") && SupportsHostKv(s.BasaltRoot, architecture))
            args.AddRange(new[] { "--kv-resident", "host" });
        // Other families choose their own window from the pack's drafter (4 to 16); a fixed 8 would narrow or widen it.
        if (flashNextFamily && pack?.HasDrafter != false)
            args.AddRange(new[] { "--spec", "8" });
        if (flashNextFamily || slots > 1)
            args.AddRange(new[] { SlotsFromKvPool(s.BasaltRoot) ? "--max-running" : "--parallel", slots.ToString(CultureInfo.InvariantCulture) });
        // Basalt fills the free RAM with experts up to a 2 GiB reserve and stops requests when other programs push free
        // RAM below it. A Custom memory policy states how much to keep free, so that amount is held instead.
        if (p.MemorySafety == "Custom" && p.CustomRamReserveGiB > 0)
            args.AddRange(new[] { "--ram-reserve-mib", ((long)Math.Round(p.CustomRamReserveGiB * 1024)).ToString(CultureInfo.InvariantCulture) });
        // Defaults for requests that name none, as with llama.cpp. Basalt has --reasoning-effort since 0.5.
        if (model?.Reasoning == true && (HasFlagTable(s.BasaltRoot) || Source(s.BasaltRoot, "serve", "config.py").Contains("\"--reasoning-effort\"", StringComparison.Ordinal)))
            args.AddRange(new[] { "--reasoning-effort", p.Options.B("Thinking") ? p.Options.S("ReasoningEffort", "medium").ToLowerInvariant() : "none" });
        args.AddRange(new[] { "--temperature", p.Options.S("Temperature", "0.7") });
        if (architecture is ("qwen4exp" or "deepseek41" or "hy4flash" or "hy_v4_flash") && PleInRam(model, ramGiB)) args.AddRange(new[] { "--ple-io", "ram" });
        return args;
    }
    const string SamplingAdopted = "BasaltSamplingAdopted";
    // Launchers before 1.4.0 did not pass thinking, effort and temperature to Basalt, so its models ran with their own
    // defaults whatever the controls showed. The first time such a profile (or a newly added pack) is opened, the
    // controls take those defaults, so it keeps answering as before; from then on they are the user's.
    public static bool AdoptModelDefaults(Profile p, ModelInfo model)
    {
        if (p.RuntimeId != Runtime || p.Options.B(SamplingAdopted)) return false;
        KeepSampling(p);
        p.SetThinking(model.Reasoning);
        p.Options["ReasoningEffort"] = "high";
        p.Options["Temperature"] = model.Metadata.TryGetValue("general.sampling.temp", out var t)
            && double.TryParse(Convert.ToString(t, CultureInfo.InvariantCulture), NumberStyles.Float, CultureInfo.InvariantCulture, out double temperature)
            ? Math.Round(Math.Clamp(temperature, 0, 2), 2) : 1.0;
        return true;
    }
    public static void KeepSampling(Profile p) => p.Options[SamplingAdopted] = true;
    public const int VramReserveMib = 2048;
    public const int ConversationCacheDiskMib = 24576;
}
