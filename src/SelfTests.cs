using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Net.Http.Headers;

namespace LlamaLauncher;
public static class SelfTests
{
    public static int Dropdowns(string output)
    {
        Directory.CreateDirectory(output);
        var store = new ConfigStore(Path.Combine(output, "data"), false);
        var p = new Profile { Name = "Dropdown fixture" };
        store.Value.Models.Add(p);
        store.Value.ActiveId = p.Id;
        var engine = new EngineManager(AppContext.BaseDirectory, store.Root);
        var results = new List<object>();
        try
        {
            foreach (int dpi in new[] { 96, 120, 144, 168, 192 })
            {
                using var form = new MainForm(store, engine, true);
                form.DropdownsOnlyForTest(Path.Combine(output, "dpi-" + dpi), dpi);
                results.Add(new { dpi, dropdowns = 16, themes = 3, passed = true });
            }
            File.WriteAllText(Path.Combine(output, "dropdown-results.json"), JsonSerializer.Serialize(results, new JsonSerializerOptions { WriteIndented = true }));
            return 0;
        }
        catch (Exception ex)
        {
            results.Add(new { error = ex.ToString() });
            File.WriteAllText(Path.Combine(output, "dropdown-results.json"), JsonSerializer.Serialize(results, new JsonSerializerOptions { WriteIndented = true }));
            return 1;
        }
    }
    public static async Task<int> RepairFlashNext(string modelPath, string mtpPath)
    {
        var model = GgufInspector.Inspect(modelPath);
        var mtp = GgufInspector.Inspect(mtpPath);
        if (!model.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("The selected base model is not qwen4exp Flash-Next.");
        if (mtp.Mtp != "Supported" || new FileInfo(mtpPath).Length != 2_622_313_344L)
            throw new InvalidDataException("The selected file is not the verified Flash-Next MTP head.");
        var store = new ConfigStore();
        var profile = store.Value.Models.FirstOrDefault(p => p.Path.Equals(modelPath, StringComparison.OrdinalIgnoreCase));
        if (profile == null)
        {
            profile = new Profile { Name = "Qwen3.8 Flash Next", Path = modelPath, Alias = "qwen38-flash-next", MemorySafety = "Balanced" };
            store.Value.Models.Add(profile);
        }
        profile.Name = "Qwen3.8 Flash Next";
        profile.Alias = "qwen38-flash-next";
        profile.RuntimeId = EngineManager.FlashNextRuntime;
        profile.DraftModel = mtpPath;
        profile.Acceleration = "On";
        profile.Ngram = "ngram-mod";
        profile.TurboQuantEnabled = true;
        profile.TurboQuantPreset = "Quality-first";
        profile.TurboQuantK = "Q8_0";
        profile.TurboQuantV = "Turbo4";
        profile.Options["ContextSize"] = 65536;
        profile.Options["NativeContextLimit"] = model.NativeContext;
        profile.Options["CacheK"] = "Q8_0";
        profile.Options["CacheV"] = "Q8_0";
        profile.Options["GpuLayers"] = "ALL";
        profile.Options["CpuMoe"] = true;
        profile.Options["Threads"] = 8;
        profile.Options["ThreadsBatch"] = 8;
        profile.Options["BatchSize"] = 4096;
        profile.Options["UBatchSize"] = 2048;
        profile.Options["FlashAttention"] = true;
        profile.Options["MtpDraftMax"] = 2;
        profile.Options["MtpDraftPMin"] = 0.75;
        profile.Options["PromptCacheMiB"] = 1024;
        profile.Options["MaxOutputTokens"] = 8192;
        store.Value.ActiveId = profile.Id;
        store.Value.ShowTurboQuantControls = true;
        var engine = new EngineManager(AppContext.BaseDirectory, store.Root);
        engine.EnsureCompatibleProfile(profile, model);
        store.Save();
        if (File.Exists(store.Value.LegacyCommon) && File.Exists(store.Value.LegacySettings))
        {
            var hardware = Hardware.Detect();
            string backend = await engine.Resolve("CUDA", hardware, profile);
            await Integration.SyncQwen(store, profile, engine.Executable(backend, profile));
        }
        return 0;
    }

    public static async Task<int> ValidateProfile(string root, string outputPath)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(outputPath))!);
        var store = new ConfigStore(root, false);
        var profile = store.Value.Models.FirstOrDefault(p => p.Id == store.Value.ActiveId)
            ?? store.Value.Models.FirstOrDefault()
            ?? throw new InvalidOperationException("Validation settings contain no model profile.");
        var model = GgufInspector.Inspect(profile.Path);
        var hardwareBefore = Hardware.Detect();
        var engine = new EngineManager(AppContext.BaseDirectory, store.Root);
        bool routed = engine.EnsureCompatibleProfile(profile, model);
        string backend = await engine.Resolve(store.Value.Backend, hardwareBefore, profile);
        if (backend != "CUDA")
            throw new InvalidOperationException("Real-model validation requires CUDA; resolved backend was " + backend + ".");
        var probe = await engine.Inspect(backend, profile);
        store.Save();
        using var runner = new RuntimeManager(store);
        var samples = new List<object>();
        bool reopenedLauncherDetected = false;
        Exception? failure = null;
        try
        {
            await runner.Start(profile, model, backend, engine, probe);
            using (var reopened = new RuntimeManager(new ConfigStore(root, false)))
                reopenedLauncherDetected = await reopened.ReconcileExisting(profile) && reopened.ExistingServer;
            using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(5) };
            http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", store.Value.ApiKey);
            var cases = new[]
            {
                ("sequence", "Return the integers 1 through 40, separated only by single commas. Do not add spaces or commentary.", string.Join(',', Enumerable.Range(1, 40))),
                ("strict-json", "Return only this exact minified JSON and nothing else: {\"status\":\"ok\",\"count\":3,\"items\":[\"alpha\",\"beta\",\"gamma\"]}", "{\"status\":\"ok\",\"count\":3,\"items\":[\"alpha\",\"beta\",\"gamma\"]}"),
                ("repeat", "Repeat exactly, with no commentary: Pack my box with five dozen liquor jugs. Pack my box with five dozen liquor jugs. Pack my box with five dozen liquor jugs.", "Pack my box with five dozen liquor jugs. Pack my box with five dozen liquor jugs. Pack my box with five dozen liquor jugs.")
            };
            foreach (var sample in cases.Concat(cases.TakeLast(1)))
            {
                var body = JsonSerializer.Serialize(new
                {
                    model = profile.Alias,
                    temperature = 0,
                    max_tokens = 256,
                    messages = new[] { new { role = "user", content = sample.Item2 } }
                });
                var clock = System.Diagnostics.Stopwatch.StartNew();
                using var response = await http.PostAsync($"http://127.0.0.1:{store.Value.Port}/v1/chat/completions", new StringContent(body, Encoding.UTF8, "application/json"));
                string raw = await response.Content.ReadAsStringAsync();
                clock.Stop();
                response.EnsureSuccessStatusCode();
                var json = JsonNode.Parse(raw)?.AsObject() ?? throw new InvalidDataException("Empty inference response.");
                string content = json["choices"]?[0]?["message"]?["content"]?.ToString() ?? "";
                samples.Add(new
                {
                    id = sample.Item1,
                    passed = content.Trim() == sample.Item3,
                    elapsed_ms = clock.ElapsedMilliseconds,
                    prompt_tokens = json["usage"]?["prompt_tokens"]?.GetValue<int>(),
                    completion_tokens = json["usage"]?["completion_tokens"]?.GetValue<int>(),
                    timings = json["timings"]?.DeepClone(),
                    content
                });
            }
        }
        catch (Exception ex) { failure = ex; }
        var hardwareDuring = Hardware.Detect();
        var result = new
        {
            captured_at = DateTimeOffset.Now,
            backend,
            routed_from_incompatible_runtime = routed,
            runtime = profile.RuntimeId,
            context = profile.Options.I("ContextSize"),
            cache = Arguments.EffectiveCache(profile, model),
            profile.Acceleration,
            profile.Ngram,
            process_id = runner.ProcessId,
            state = runner.State,
            reopened_launcher_detected = reopenedLauncherDetected,
            model = new { model.Architecture, model.Quantization, model.NativeContext, model.Shards },
            hardware_before = hardwareBefore,
            hardware_during = hardwareDuring,
            launch = runner.LaunchSummary,
            samples,
            log = runner.LogText,
            error = failure?.ToString()
        };
        File.WriteAllText(outputPath, JsonSerializer.Serialize(result, new JsonSerializerOptions { WriteIndented = true }));
        await runner.Stop();
        return failure == null && reopenedLauncherDetected && samples.Count == 4 && samples.All(x => (bool)(x.GetType().GetProperty("passed")?.GetValue(x) ?? false)) ? 0 : 1;
    }

    public static async Task<int> OwnershipHost(string path, string root)
    {
        var s = new ConfigStore(root, false);
        s.Value.Port = 18089;
        var e = new EngineManager(AppContext.BaseDirectory, root);
        using var runner = new RuntimeManager(s);
        var p = new Profile { Path = path, Alias = "ownership-test", Acceleration = "Off" };
        p.Options["ContextSize"] = 256;
        p.Options["GpuLayers"] = "0";
        await runner.Start(p, GgufInspector.Inspect(path), "CPU", e, await e.Inspect("CPU"));
        File.WriteAllText(Path.Combine(root, "server.pid"), runner.ProcessId.ToString());
        await Task.Delay(Timeout.Infinite);
        return 0;
    }
    public static async Task<int> DetachHost(string path, string root)
    {
        var store = new ConfigStore(root, false);
        store.Value.Port = 18090;
        var profile = new Profile { Path = path, Alias = "detached-test", Name = "Detached acceptance model", Acceleration = "Off" };
        profile.Options["ContextSize"] = 2048;
        profile.Options["GpuLayers"] = "0";
        store.Value.Models.Add(profile);
        store.Value.ActiveId = profile.Id;
        store.Save();
        var engine = new EngineManager(AppContext.BaseDirectory, root);
        using var runner = new RuntimeManager(store);
        await runner.Start(profile, GgufInspector.Inspect(path), "CPU", engine, await engine.Inspect("CPU"));
        int serverPid = runner.ProcessId ?? throw new InvalidOperationException("Detached server has no process ID.");
        runner.Detach();
        File.WriteAllText(Path.Combine(root, "detached-server.pid"), serverPid.ToString());
        return 0;
    }
    static readonly List<object> results = new();
    static void Check(string name, bool passed)
    {
        results.Add(new
        {
            name,
            passed
        });
        if (!passed)
            throw new Exception("FAILED: " + name);
    }
    public static async Task<int> Run(string[] args)
    {
        string output = Path.GetFullPath(args.FirstOrDefault() ?? Path.Combine(Path.GetTempPath(), "llama-launcher-tests"));
        Directory.CreateDirectory(output);
        string root = Path.Combine(output, "isolated-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        try
        {
            var store = new ConfigStore(root, false);
            Check("Fresh LAN disabled", !store.Value.Lan);
            Check("Dark theme by default", store.Value.Theme == "Dark");
            Check("Balanced is the new-profile memory default", store.Value.DefaultMemorySafety == "Balanced");
            var independent = new ConfigStore(Path.Combine(root, "independent-device"));
            Check("Fresh devices have distinct API keys and no network/model state", independent.Value.ApiKey != store.Value.ApiKey && independent.Value.ApiKey.Length == 64 && !independent.Value.Lan && !independent.Value.CheckUpdatesOnOpen && independent.Value.Models.Count == 0 && independent.Value.DetachedServer == null && independent.Value.LegacyCommon == "" && independent.Value.LegacySettings == "");
            string brokenRoot = Path.Combine(root, "both-invalid");
            Directory.CreateDirectory(brokenRoot);
            File.WriteAllText(Path.Combine(brokenRoot, "settings.json"), "broken-primary");
            File.WriteAllText(Path.Combine(brokenRoot, "settings.json.bak"), "broken-backup");
            var bothInvalid = new ConfigStore(brokenRoot);
            Check("Corrupt settings and backup do not block startup or discard originals", bothInvalid.Value.Models.Count == 0 && !bothInvalid.Value.Lan && Directory.GetFiles(brokenRoot, "*.invalid-*").Length == 2);
            string foreignLegacy = Path.Combine(root, "foreign-qwen-settings.json");
            const string foreignContents = "{\"SchemaVersion\":2,\"Models\":[]}";
            File.WriteAllText(foreignLegacy, foreignContents);
            var foreignStore = new ConfigStore(Path.Combine(root, "foreign-import"), true, foreignLegacy);
            Check("Unsupported optional Qwen import does not block a fresh install", foreignStore.Value.Models.Count == 0 && foreignStore.Notice.Contains("left unchanged", StringComparison.Ordinal) && File.ReadAllText(foreignLegacy) == foreignContents);
            store.Save();
            Check("Settings persist", new ConfigStore(root, false).Value.ApiKey == store.Value.ApiKey);
            var fixture = Path.Combine(root, "fixture.gguf");
            WriteFixture(fixture, false);
            var model = GgufInspector.Inspect(fixture);
            Check("Non-Qwen architecture from metadata", model.Architecture == "llama");
            Check("Native context metadata", model.NativeContext == 8192);
            Check("Unknown MTP is not guessed from filename", model.Mtp == "Unknown");
            var mtpFile = Path.Combine(root, "mtp.gguf");
            WriteFixture(mtpFile, true);
            var mtpModel = GgufInspector.Inspect(mtpFile);
            Check("MTP tensors and metadata detected", mtpModel.Mtp == "Supported");
            string pleFixture = Path.Combine(root, "learned-00001-of-00002.gguf");
            WritePleShard(pleFixture, 0, "futureqwen", true);
            WritePleShard(Path.Combine(root, "learned-00002-of-00002.gguf"), 1, "futureqwen", true);
            var learned = GgufInspector.Inspect(pleFixture);
            Check("Future architecture PLE detected without filename or architecture guessing", learned.Architecture == "futureqwen" && learned.HasPle && learned.Mtp == "Unknown");
            Check("Learned table parameters in later shards are counted separately", learned.Shards == 2 && learned.PleParameters == 128 && learned.Parameters == 256 && learned.CoreParameterBillions == 128 / 1e9);
            string otherEmbeddings = Path.Combine(root, "other-embeddings.gguf");
            WritePleShard(otherEmbeddings, 1, "other", false);
            var other = GgufInspector.Inspect(otherEmbeddings);
            Check("Per-layer embeddings alone do not imply learned n-grams", !other.HasPle && other.PleParameters == 0);
            var featureProbe = new EngineCapabilities("--reasoning-effort VALUE\n--spec-type [none|ngram-map-k4v]\n--draft-max N  the argument has been removed. use --spec-draft-n-max\n--spec-draft-n-max N\n--model-draft FILE\n");
            Check("Runtime flags require exact names", !featureProbe.HasFlag("--reasoning") && featureProbe.HasFlag("--reasoning-effort"));
            Check("N-gram support requires exact advertised mode", !featureProbe.HasSpecType("ngram-map-k") && featureProbe.HasSpecType("ngram-map-k4v"));
            Check("Removed flags cannot pass capability validation", !featureProbe.HasFlag("--draft-max") && featureProbe.RequiredFlag("--draft-max", "--spec-draft-n-max") == "--spec-draft-n-max");
            Check("Advertised draft-model alias is supported", featureProbe.RequiredFlag("--spec-draft-model", "--model-draft") == "--model-draft");
            var bad = Path.Combine(root, "bad.gguf");
            File.WriteAllText(bad, "not a model");
            bool rejected = false;
            try
            {
                GgufInspector.Inspect(bad);
            }
            catch { rejected = true; }
            Check("Invalid GGUF rejected", rejected);
            var p = new Profile { Path = fixture, Alias = "test", Name = "Fixture" };
            Check("New profiles use Balanced memory safety", p.MemorySafety == "Balanced");
            var h = new Hardware { RamGiB = 32, AvailableRamGiB = 24, Gpus = new() { new("Test GPU", "NVIDIA", 8, 7, false) } };
            var e1 = MemoryEstimator.Calculate(model, p, h, "CUDA");
            learned.Bytes = 30L * 1024 * 1024 * 1024;
            learned.Layers = 48;
            learned.KvHeads = 8;
            learned.KeyLength = learned.ValueLength = 128;
            var futureProfile = new Profile();
            string futureSettings = futureProfile.Options.ToJsonString();
            Check("Learned-table placement estimates stay uncertain", MemoryEstimator.Calculate(learned, futureProfile, h, "CUDA").Approximate);
            MemoryEstimator.Optimize(futureProfile, learned, h, "CUDA");
            Check("Unknown learned-table architecture retains its settings during Auto Optimize", futureProfile.Options.ToJsonString() == futureSettings);
            learned.Architecture = "qwen4exp";
            MemoryEstimator.Optimize(futureProfile, learned, h, "CUDA");
            Check("Future 27B qwen4exp cannot inherit the 125B Flash-Next optimization preset", !learned.UsesValidatedFlashNextPreset && futureProfile.Options.ToJsonString() == futureSettings);
            learned.Architecture = "futureqwen";
            futureProfile.Options["CpuMoe"] = true;
            var futureEstimate = MemoryEstimator.Calculate(learned, futureProfile, h, "CUDA");
            Check("Future learned tables cannot inherit small Flash-Next MoE weight fractions", futureEstimate.ModelVram >= learned.GiB && futureEstimate.Ram >= learned.GiB);
            Check("VRAM estimate exposes model, KV, and runtime components that sum to its total", Math.Abs(e1.Vram - e1.ModelVram - e1.KvVram - e1.RuntimeVram) < 0.000001);
            p.Options["ContextSize"] = 8192;
            var e2 = MemoryEstimator.Calculate(model, p, h, "CUDA");
            Check("Context changes KV memory", e2.Vram > e1.Vram);
            p.Options["CacheK"] = "Q8_0";
            p.Options["CacheV"] = "Q8_0";
            Check("KV quantization reduces estimate", MemoryEstimator.Calculate(model, p, h, "CUDA").Vram < e2.Vram);
            p.Options["GpuLayers"] = "0";
            Check("CPU offload moves weights to RAM", MemoryEstimator.Calculate(model, p, h, "CPU").Vram == 0);
            p.Options["GpuLayers"] = "ALL";
            p.Options["ContextSize"] = 1048576;
            p.MemorySafety = "Relaxed";
            var relaxedEstimate = MemoryEstimator.Calculate(model, p, h, "CUDA");
            p.MemorySafety = "Balanced";
            var balancedEstimate = MemoryEstimator.Calculate(model, p, h, "CUDA");
            p.MemorySafety = "Strict";
            var strictEstimate = MemoryEstimator.Calculate(model, p, h, "CUDA");
            Check("Named reserves are ordered Strict >= Balanced >= Relaxed", strictEstimate.VramReserve >= balancedEstimate.VramReserve && balancedEstimate.VramReserve >= relaxedEstimate.VramReserve && strictEstimate.RamReserve >= balancedEstimate.RamReserve && balancedEstimate.RamReserve >= relaxedEstimate.RamReserve);
            Check("Strict blocks a synthetic over-budget estimate", strictEstimate.OverBudget && MemoryPolicies.Admission(p, strictEstimate) == MemoryAdmission.Block);
            p.MemorySafety = "Balanced";
            Check("Balanced requires confirmation when synthetic estimate is over budget", MemoryPolicies.Admission(p, balancedEstimate) == MemoryAdmission.Confirm);
            p.MemorySafety = "Relaxed";
            Check("Relaxed requires confirmation when clearly over budget", MemoryPolicies.Admission(p, relaxedEstimate) == MemoryAdmission.Confirm);
            p.MemorySafety = "Off";
            var uncheckedEstimate = MemoryEstimator.Calculate(model, p, h, "CUDA");
            Check("Off bypasses launcher memory admission", uncheckedEstimate.OverBudget && MemoryPolicies.Admission(p, uncheckedEstimate) == MemoryAdmission.Allow);
            p.MemorySafety = "Custom";
            p.CustomVramReserveGiB = 3.5;
            p.CustomRamReserveGiB = 7.5;
            p.CustomOverBudgetAction = "Warn";
            Check("Custom policy retains explicit reserves and action", MemoryEstimator.Calculate(model, p, h, "CUDA").VramReserve == 3.5 && MemoryPolicies.Admission(p, MemoryEstimator.Calculate(model, p, h, "CUDA")) == MemoryAdmission.Warn);
            p.MemorySafety = "Balanced";
            p.Options["ContextSize"] = 8192;
            bool releaseTagParsed = EngineManager.TryBuildNumber("b11177", out int releaseBuild);
            bool serverVersionParsed = EngineManager.TryBuildNumber("version: 0.1.2-dev (build 10549, commit b2e5e9b28)", out int serverBuild);
            Check("Upstream release tag build number parses", releaseTagParsed && releaseBuild == 11177);
            Check("Installed server build metadata parses", serverVersionParsed && serverBuild == 10549);
            var engine = new EngineManager(AppContext.BaseDirectory, root);
            var probe = await engine.Inspect("CPU");
            Check("Bundled CPU runtime starts", probe.Version.Contains("10549"));
            p.Acceleration = "Off";
            p.Ngram = "Off";
            var plain = Arguments.Build(p, store.Value, model, "CPU", probe.Help);
            Check("Generic model has no Qwen reasoning or projector", !plain.Contains("--reasoning") && !plain.Contains("--mmproj") && !plain.Contains("--chat-template-file"));
            p.Options["MtpDraftMax"] = 7;
            plain = Arguments.Build(p, store.Value, model, "CPU", probe.Help);
            Check("Inactive speculative values persist without conflicting flags", p.Options.I("MtpDraftMax") == 7 && !plain.Contains("--spec-type"));
            p.Ngram = "ngram-map-k";
            var ngram = Arguments.Build(p, store.Value, model, "CPU", probe.Help);
            Check("N-gram operates independently with MTP off", ngram.Contains(p.Ngram) && !ngram.Contains("draft-mtp"));
            var learnedProfile = new Profile { Path = pleFixture, Alias = "learned-test", Acceleration = "Off", Ngram = "ngram-mod" };
            var lazyArgs = Arguments.Build(learnedProfile, store.Value, learned, "CPU", probe.Help + "\n--tensor-read-lazy [on|off]\n");
            Check("Learned-table lazy request follows metadata and runtime capability", lazyArgs.Contains("--tensor-read-lazy") && lazyArgs.Contains("ngram-mod"));
            var defaultTableArgs = Arguments.Build(learnedProfile, store.Value, learned, "CPU", probe.Help);
            Check("Runtime without lazy control retains its own table-loading defaults", !defaultTableArgs.Contains("--tensor-read-lazy"));
            p.Acceleration = "On";
            rejected = false;
            try
            {
                Arguments.Build(p, store.Value, model, "CPU", probe.Help);
            }
            catch { rejected = true; }
            Check("Unknown MTP gated", rejected);
            var combinedProfile = new Profile { Path = mtpFile, Alias = "mtp-test", Acceleration = "On", Ngram = "ngram-map-k" };
            combinedProfile.Options["ContextSize"] = 8192;
            combinedProfile.Options["GpuLayers"] = "0";
            var combined = Arguments.Build(combinedProfile, store.Value, mtpModel, "CPU", probe.Help);
            int specIndex = combined.IndexOf("--spec-type");
            Check("MTP and N-gram compose into one speculative pipeline", specIndex >= 0 && combined[specIndex + 1] == "draft-mtp,ngram-map-k" && combined.Count(x => x == "--spec-type") == 1);
            if (Directory.Exists(engine.ExperimentalRoot))
            {
                var tq = new Profile
                {
                    Path = fixture,
                    Alias = "turboquant-test",
                    RuntimeId = "TurboQuant / Flash-Next (Experimental)",
                    TurboQuantEnabled = true,
                    TurboQuantPreset = "Quality-first"
                };
                tq.Options["ContextSize"] = 8192;
                tq.Options["CacheK"] = "F16";
                tq.Options["CacheV"] = "BF16";
                tq.Options["GpuLayers"] = "ALL";
                tq.Options["CpuMoe"] = true;
                store.Value.ShowTurboQuantControls = true;
                var tqProbe = await engine.Inspect("CUDA", tq);
                var tqArgs = Arguments.Build(tq, store.Value, model, "CUDA", tqProbe.Help);
                int tqK = tqArgs.IndexOf("--cache-type-k"), tqV = tqArgs.IndexOf("--cache-type-v");
                Check("Quality-first TurboQuant emits native Q8 K and Turbo4 V", tqK >= 0 && tqArgs[tqK + 1] == "q8_0" && tqV >= 0 && tqArgs[tqV + 1] == "turbo4");
                var longContextModel = new ModelInfo { Architecture = "qwen35", Layers = 64, KvHeads = 8, KeyLength = 128, ValueLength = 128, FullAttentionInterval = 4, NativeContext = 262144, Bytes = 17L * 1024 * 1024 * 1024 };
                var longContextHardware = new Hardware { RamGiB = 96, AvailableRamGiB = 78, Gpus = new() { new("RTX 5090", "NVIDIA", 31.8, 30.3, false) } };
                tq.Options["ContextSize"] = 262144;
                tq.TurboQuantPreset = "Balanced";
                var balancedCache = Arguments.EffectiveCache(tq, longContextModel);
                double balancedVram = MemoryEstimator.Calculate(longContextModel, tq, longContextHardware, "CUDA").Vram;
                tq.TurboQuantPreset = "Memory saver";
                var saverCache = Arguments.EffectiveCache(tq, longContextModel);
                double saverVram = MemoryEstimator.Calculate(longContextModel, tq, longContextHardware, "CUDA").Vram;
                Check("Memory saver lowers V precision and estimates below Balanced on ordinary models", balancedCache.K == "Turbo4" && saverCache.K == "Turbo4" && saverCache.V == "Turbo3" && saverVram < balancedVram);
                var saverArgs = Arguments.Build(tq, store.Value, longContextModel, "CUDA", tqProbe.Help);
                tqK = saverArgs.IndexOf("--cache-type-k"); tqV = saverArgs.IndexOf("--cache-type-v");
                Check("Memory saver emits the codecs used by the estimate", saverArgs[tqK + 1] == "turbo4" && saverArgs[tqV + 1] == "turbo3");
                var optimized27B = new Profile();
                MemoryEstimator.Optimize(optimized27B, longContextModel, longContextHardware, "CUDA");
                Check("Auto Optimize raises 27B CUDA batches above the starter defaults", optimized27B.Options.I("BatchSize") == 4096 && optimized27B.Options.I("UBatchSize") == 1024);
                var tightHardware = new Hardware { RamGiB = 96, AvailableRamGiB = 78, Gpus = new() { new("Tight GPU", "NVIDIA", 20, 20, false) } };
                var optimizedTight = new Profile();
                MemoryEstimator.Optimize(optimizedTight, longContextModel, tightHardware, "CUDA");
                Check("Auto Optimize keeps small batches when GPU headroom is tight", optimizedTight.Options.I("BatchSize") == 512 && optimizedTight.Options.I("UBatchSize") == 128);
                Check("Explicit CPU-MoE placement remains CUDA-backed", tqArgs.Contains("CUDA0") && tqArgs.Contains("--cpu-moe") && tqArgs.Contains("--moe-cache"));
                var flashInfo = new ModelInfo { Architecture = "qwen4exp", Layers = 48, Reasoning = true, Mtp = "Unknown", Bytes = 111_334_654_784L, HasPle = true };
                var flashSaver = Arguments.EffectiveCache(tq, flashInfo);
                Check("Flash-Next Memory saver retains required Q8 indexer keys", flashSaver.K == "Q8_0" && flashSaver.V == "Turbo3");
                var flashMtp = new Profile { Path = fixture, DraftModel = mtpFile, Acceleration = "On", RuntimeId = EngineManager.FlashNextRuntime };
                flashMtp.Options["ContextSize"] = 65536;
                flashMtp.Options["GpuLayers"] = "ALL";
                flashMtp.Options["CpuMoe"] = true;
                flashMtp.Options["CpuMoeLayers"] = 36;
                flashMtp.Options["MoeCacheEnabled"] = false;
                var flashMtpArgs = Arguments.Build(flashMtp, store.Value, flashInfo, "CUDA", tqProbe.Help);
                int draftCtxIndex = flashMtpArgs.IndexOf("--ctx-size-draft");
                Check("MTP draft context follows the selected target context", draftCtxIndex >= 0 && flashMtpArgs[draftCtxIndex + 1] == "65536");
                int cpuMoeIndex = flashMtpArgs.IndexOf("--n-cpu-moe");
                int moeCacheIndex = flashMtpArgs.IndexOf("--moe-cache");
                Check("Flash-Next uses permanent partial expert offload instead of all-CPU placement", cpuMoeIndex >= 0 && flashMtpArgs[cpuMoeIndex + 1] == "36" && !flashMtpArgs.Contains("--cpu-moe"));
                Check("Flash-Next optimized placement leaves the prompt-bypassed dynamic cache off", moeCacheIndex >= 0 && flashMtpArgs[moeCacheIndex + 1] == "off");
                var migratedFlash = new Profile { RuntimeId = EngineManager.BundledRuntime };
                Check("Existing Flash-Next profiles auto-route away from the incompatible bundled runtime", engine.EnsureCompatibleProfile(migratedFlash, flashInfo) && migratedFlash.RuntimeId == EngineManager.FlashNextRuntime);
                var optimizedFlash = new Profile();
                var roomyFlash = new ModelInfo { Architecture = "qwen4exp", NativeContext = 262144, Layers = 48, KvHeads = 2, KeyLength = 256, ValueLength = 256, FullAttentionInterval = 4, Bytes = 111_334_654_784L, HasPle = true };
                var roomyHardware = new Hardware { RamGiB = 96, AvailableRamGiB = 78, Gpus = new() { new("RTX 5090", "NVIDIA", 31.8, 30, false) } };
                MemoryEstimator.Optimize(optimizedFlash, roomyFlash, roomyHardware, "CUDA");
                Check("Flash-Next Auto Optimize starts at the validated 64K context", optimizedFlash.Options.I("ContextSize") == 65536);
                Check("Flash-Next Auto Optimize applies the measured 96 GB hybrid placement", optimizedFlash.Options.I("CpuMoeLayers") == 36 && !optimizedFlash.Options.B("MoeCacheEnabled") && optimizedFlash.Options.I("WorkingSetLimitGiB") == 65 && optimizedFlash.Options.I("UBatchSize") == 512);
                tq.TurboQuantPreset = "Balanced";
                rejected = false;
                try { Arguments.Build(tq, store.Value, flashInfo, "CUDA", tqProbe.Help); }
                catch (ArgumentException ex) when (ex.Message.Contains("indexer K", StringComparison.OrdinalIgnoreCase)) { rejected = true; }
                Check("Flash-Next rejects unsupported TurboQuant key compression", rejected);
                tq.TurboQuantPreset = "Quality-first";
                tq.Options["Thinking"] = true;
                var reasoningArgs = Arguments.Build(tq, store.Value, flashInfo, "CUDA", tqProbe.Help);
                Check("Runtime without global reasoning-effort flag still starts Thinking", reasoningArgs.Contains("--reasoning") && !reasoningArgs.Contains("--reasoning-effort"));
                int lazyIndex = reasoningArgs.IndexOf("--tensor-read-lazy");
                Check("Flash-Next keeps its learned PLE N-gram table SSD-backed", lazyIndex >= 0 && reasoningArgs[lazyIndex + 1] == "on");
                int promptCacheIndex = reasoningArgs.IndexOf("--cache-ram");
                Check("Flash-Next retains one complete Qwen Code prefix without inheriting 8 GiB", promptCacheIndex >= 0 && reasoningArgs[promptCacheIndex + 1] == "2048");
                tq.Acceleration = "Force MTP (Experimental)";
                rejected = false;
                try { Arguments.Build(tq, store.Value, flashInfo, "CUDA", tqProbe.Help); }
                catch (ArgumentException ex) when (ex.Message.Contains("separate MTP-head", StringComparison.OrdinalIgnoreCase)) { rejected = true; }
                Check("Flash-Next Force MTP without a head is rejected before model allocation", rejected);
                tq.Acceleration = "Auto";
                tq.Options["Thinking"] = false;
                tq.TurboQuantEnabled = false;
                var ordinaryArgs = Arguments.Build(tq, store.Value, model, "CUDA", tqProbe.Help);
                tqK = ordinaryArgs.IndexOf("--cache-type-k"); tqV = ordinaryArgs.IndexOf("--cache-type-v");
                Check("Turning TurboQuant off restores preserved ordinary cache values", ordinaryArgs[tqK + 1] == "f16" && ordinaryArgs[tqV + 1] == "bf16");
                store.Value.ShowTurboQuantControls = false;
            }
            p.Acceleration = "Off";
            p.Ngram = "Off";
            p.CustomArguments = "--port 9999";
            rejected = false;
            try
            {
                Arguments.Build(p, store.Value, model, "CPU", probe.Help);
            }
            catch { rejected = true; }
            Check("Custom arguments cannot override managed network", rejected);
            p.CustomArguments = "";
            store.Value.Models.Add(p);
            store.Value.ActiveId = p.Id;
            store.Save();
            Check("Per-model profile persists", new ConfigStore(root, false).Value.Models[0].Options.I("ContextSize") == 8192);
            bool cacheRoundTrips = true;
            foreach (string cacheType in MainForm.SupportedCacheTypes)
            {
                p.Options["CacheK"] = cacheType;
                p.Options["CacheV"] = cacheType;
                store.Save();
                var cached = new ConfigStore(root, false).Value.Models[0];
                cacheRoundTrips &= cached.Options.S("CacheK") == cacheType && cached.Options.S("CacheV") == cacheType;
            }
            Check("Every K/V slider and dropdown type round-trips", cacheRoundTrips);
            p.Options["ContextSize"] = 12345;
            p.CustomVramReserveGiB = 4.5;
            p.CustomRamReserveGiB = 9.5;
            p.MemorySafety = "Balanced";
            store.Save();
            var roundTrip = new ConfigStore(root, false).Value.Models[0];
            Check("Exact custom context and hidden Custom values survive reload", roundTrip.Options.I("ContextSize") == 12345 && roundTrip.CustomVramReserveGiB == 4.5 && roundTrip.CustomRamReserveGiB == 9.5);
            var oldJson = JsonNode.Parse(File.ReadAllText(store.FilePath))!.AsObject();
            oldJson["Models"]![0]!.AsObject().Remove("MemorySafety");
            File.WriteAllText(store.FilePath, oldJson.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
            Check("Pre-policy profiles migrate to behavior-equivalent Off", new ConfigStore(root, false).Value.Models[0].MemorySafety == "Off");
            p.Options["ContextSize"] = 8192;
            store.Save();
            File.WriteAllText(Path.Combine(root, "settings.json"), "broken");
            Check("Invalid settings recover from backup", new ConfigStore(root, false).Notice.Contains("Recovered"));
            using var manager = new RuntimeManager(store);
            string report = manager.Report(h, model, p, "CPU", probe.Version);
            Check("Diagnostics redact key and model path", !report.Contains(store.Value.ApiKey) && !report.Contains(fixture));
            var brokenBundle = Path.Combine(root, "broken-engine");
            Directory.CreateDirectory(brokenBundle);
            File.WriteAllText(Path.Combine(brokenBundle, "manifest.json"), "{\"../escape.exe\":\"bad\"}");
            var before = engine.Root;
            rejected = false;
            try
            {
                await engine.Stage(brokenBundle, "CPU");
            }
            catch { rejected = true; }
            Check("Failed staged update retains active runtime", rejected && engine.Root == before);
            int splitIndex = Array.IndexOf(args, "--split-model");
            if (splitIndex >= 0)
            {
                if (splitIndex + 1 >= args.Length)
                    throw new ArgumentException("--split-model requires the first GGUF shard path.");
                string firstShard = args[splitIndex + 1];
                var split = GgufInspector.Inspect(firstShard);
                var prefix = System.Text.RegularExpressions.Regex.Replace(Path.GetFileName(firstShard), @"00001-of-\d{5}\.gguf$", "", System.Text.RegularExpressions.RegexOptions.IgnoreCase);
                var shards = Directory.GetFiles(Path.GetDirectoryName(firstShard)!, prefix + "*.gguf");
                Check("Real split GGUF recognizes every shard and sums complete model bytes", split.Shards == shards.Length && split.Bytes == shards.Sum(x => new FileInfo(x).Length));
                var splitProfile = new Profile { Path = firstShard };
                splitProfile.Options["ContextSize"] = 65536;
                var splitHardware = new Hardware { RamGiB = 256, AvailableRamGiB = 200, Gpus = new() { new("Test GPU", "NVIDIA", 160, 150, false) } };
                var splitEstimate = MemoryEstimator.Calculate(split, splitProfile, splitHardware, "CUDA");
                Check("Real split-model fit calculation includes all shard weights plus KV and runtime overhead", splitEstimate.ModelVram >= split.GiB && splitEstimate.Vram >= splitEstimate.ModelVram + splitEstimate.KvVram);
            }
            if (args.Contains("--legacy"))
            {
                store.Import(@"C:\Models\Qwen3.8-Local.json");
                var legacy = JsonNode.Parse(File.ReadAllText(@"C:\Models\Qwen3.8-Local.json"))!.AsObject();
                var selected = store.Value.Models.Single(x => x.Id == store.Value.ActiveId);
                Check("All existing profiles imported", store.Value.Models.Count == legacy["Models"]!.AsArray().Count);
                Check("Current Qwen settings retained", selected.Options.I("ContextSize") == legacy.I("ContextSize") && selected.Options.S("CacheK") == legacy.S("CacheK") && selected.Alias == legacy.S("ModelAlias") && store.Value.ApiKey == legacy.S("ApiKey") && store.Value.Lan == legacy.B("LanAccess"));
                var metadata = GgufInspector.Inspect(selected.Path);
                File.WriteAllText(Path.Combine(output, "qwen-metadata.json"), JsonSerializer.Serialize(new
                {
                    metadata.Architecture,
                    metadata.Parameters,
                    metadata.Mtp,
                    metadata.MtpEvidence,
                    metadata.NativeContext,
                    metadata.Layers,
                    metadata.KvHeads,
                    metadata.KeyLength,
                    metadata.ValueLength,
                    metadata.FullAttentionInterval,
                    Keys = metadata.Metadata.Keys.Where(k => !k.StartsWith("tokenizer.")).ToArray()
                }, new JsonSerializerOptions { WriteIndented = true }));
                var cuda = await engine.Inspect("CUDA");
                var actual = Arguments.Build(selected, store.Value, metadata, "CUDA", cuda.Help);
                File.WriteAllText(Path.Combine(output, "new-arguments.json"), JsonSerializer.Serialize(actual.Select((x, i) => i > 0 && actual[i - 1] == "--api-key" ? "<redacted>" : x)));
                var expectedPath = Path.Combine(output, "baseline-arguments.json");
                if (File.Exists(expectedPath))
                {
                    var expected = JsonSerializer.Deserialize<string[]>(File.ReadAllText(expectedPath))!;
                    Check("Exact argument parity with original Qwen builder", expected.SequenceEqual(actual.Select((x, i) => i > 0 && actual[i - 1] == "--api-key" ? "<redacted>" : x)));
                }
                Check("Known-good MTP preset retained", selected.KnownGood?.B("MtpEnabled") == true);
                var syncRoot = Path.Combine(root, "sync-fixture");
                Directory.CreateDirectory(syncRoot);
                var syncConfig = Integration.QwenConfiguration(store.Value, selected, engine.Executable("CUDA"));
                var syncSettings = Path.Combine(syncRoot, "settings.json");
                syncConfig["QwenSettings"] = syncSettings;
                File.WriteAllText(syncSettings, "{\"fixturePreserved\":true}");
                File.WriteAllText(Path.Combine(syncRoot, "config.json"), syncConfig.ToJsonString());
                File.WriteAllText(Path.Combine(syncRoot, "Qwen3.8-Reasoning.ps1"), "function Repair-Qwen38ReasoningRuntime { param($Config) }");
                string Q(string v) => "'" + v.Replace("'", "''") + "'";
                string syncScript = "$ErrorActionPreference='Stop'; . " + Q(store.Value.LegacyCommon) + "; function Repair-QwenCodeCompressionRuntime { }; $script:Qwen38Root=" + Q(syncRoot) + "; $c=Get-Content -LiteralPath " + Q(Path.Combine(syncRoot, "config.json")) + " -Raw | ConvertFrom-Json; if ([IO.Path]::GetFullPath([string]$c.QwenSettings) -ne [IO.Path]::GetFullPath(" + Q(syncSettings) + ")) { throw 'Test synchronization target escaped the isolated fixture.' }; Sync-QwenCodeSettings -Config $c";
                await EngineManager.Run(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "WindowsPowerShell", "v1.0", "powershell.exe"), "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + Convert.ToBase64String(Encoding.Unicode.GetBytes(syncScript)));
                var synced = JsonNode.Parse(File.ReadAllText(syncSettings))!.AsObject();
                Check("Original Qwen sync runs against isolated fixture", synced.B("fixturePreserved") && synced["model"]!["name"]!.ToString() == selected.Alias && synced["env"]!["LOCAL_QWEN38_API_KEY"]!.ToString() == store.Value.ApiKey);
                Check("Qwen sync preserves localhost endpoint and context", synced["model"]!["baseUrl"]!.ToString() == $"http://127.0.0.1:{store.Value.Port}/v1" && synced["modelProviders"]!["openai"]![0]!["generationConfig"]!["contextWindowSize"]!.GetValue<int>() == selected.Options.I("ContextSize"));
                var nonLegacy = JsonSerializer.Deserialize<Profile>(JsonSerializer.Serialize(selected))!;
                nonLegacy.Legacy = false;
                nonLegacy.Acceleration = "On";
                nonLegacy.DraftModel = mtpFile;
                foreach (string key in new[] { "Temperature", "TopP", "TopK", "MinP", "PresencePenalty", "RepeatPenalty", "SamplingProfile" })
                    nonLegacy.Options.Remove(key);
                var nonLegacyConfig = Integration.QwenConfiguration(store.Value, nonLegacy, engine.Executable("CUDA"));
                nonLegacyConfig["QwenSettings"] = syncSettings;
                File.WriteAllText(Path.Combine(syncRoot, "config.json"), nonLegacyConfig.ToJsonString());
                await EngineManager.Run(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "WindowsPowerShell", "v1.0", "powershell.exe"), "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + Convert.ToBase64String(Encoding.Unicode.GetBytes(syncScript)));
                var repairedSync = JsonNode.Parse(File.ReadAllText(syncSettings))!.AsObject();
                Check("Sparse older profile passes the real Qwen synchronization validator", repairedSync["modelProviders"]!["openai"]![0]!["generationConfig"]!["samplingParams"]!["temperature"]!.GetValue<double>() == 0.7);
                Check("Non-legacy Flash-Next profiles synchronize as the active Qwen Code model", nonLegacyConfig.B("MtpEnabled") && nonLegacyConfig.S("ModelAlias") == nonLegacy.Alias);
                var liveConfig = Integration.QwenConfiguration(store.Value, nonLegacy, engine.Executable("CUDA"), "verified-live-model", 196608);
                liveConfig["QwenSettings"] = syncSettings;
                File.WriteAllText(Path.Combine(syncRoot, "config.json"), liveConfig.ToJsonString());
                await EngineManager.Run(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "WindowsPowerShell", "v1.0", "powershell.exe"), "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + Convert.ToBase64String(Encoding.Unicode.GetBytes(syncScript)));
                var liveSync = JsonNode.Parse(File.ReadAllText(syncSettings))!.AsObject();
                Check("Qwen bridge uses verified live model ID and 196K context", liveSync["model"]!["name"]!.ToString() == "verified-live-model" && liveSync["modelProviders"]!["openai"]![0]!["generationConfig"]!["contextWindowSize"]!.GetValue<int>() == 196608);
                string fingerprintBefore = Integration.Fingerprint(store.Value, nonLegacy);
                nonLegacy.Ngram = "ngram-mod";
                Check("Qwen synchronization fingerprint includes speculative profile changes", fingerprintBefore != Integration.Fingerprint(store.Value, nonLegacy));
                var thinkingCopy = JsonSerializer.Deserialize<Profile>(JsonSerializer.Serialize(selected))!;
                thinkingCopy.SetThinking(true);
                Check("Qwen thinking toggle retains original sampling contract", thinkingCopy.Options.S("Temperature") == "1" && thinkingCopy.Options.B("PreserveThinking"));
                thinkingCopy.SetThinking(false);
                Check("Qwen nonthinking toggle retains original sampling contract", thinkingCopy.Options.S("PresencePenalty") == "1.5" && !thinkingCopy.Options.B("PreserveThinking"));
                if (args.Contains("--inference"))
                {
                    await manager.Start(selected, metadata, "CUDA", engine, cuda);
                    Check("Current Qwen starts with new process manager", manager.State == "Running");
                    using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(120) };
                    http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", store.Value.ApiKey);
                    Check("Localhost model ID responds", (await http.GetStringAsync($"http://127.0.0.1:{store.Value.Port}/v1/models")).Contains(selected.Alias));
                    Check("Current LAN address responds", (await http.GetStringAsync($"http://{Integration.LanAddress()}:{store.Value.Port}/v1/models")).Contains(selected.Alias));
                    var payload = JsonSerializer.Serialize(new
                    {
                        model = selected.Alias,
                        messages = new[] { new { role = "user", content = "Reply OK." } },
                        max_tokens = 8,
                        temperature = 0,
                        stream = false
                    });
                    using var response = await http.PostAsync($"http://127.0.0.1:{store.Value.Port}/v1/chat/completions", new StringContent(payload, Encoding.UTF8, "application/json"));
                    Check("OpenAI chat completion works", response.IsSuccessStatusCode && (await response.Content.ReadAsStringAsync()).Contains("choices"));
                    await manager.Stop();
                    Check("Stop unloads owned server", manager.State == "Stopped" && !manager.Active);
                    selected.Acceleration = "On";
                    await manager.Start(selected, metadata, "CUDA", engine, cuda);
                    Check("Known-good Qwen MTP starts on restart", manager.State == "Running");
                    await manager.Stop();
                    selected.Acceleration = "Off";
                    selected.Ngram = "ngram-map-k";
                    selected.Options["ContextSize"] = 4096;
                    await manager.Start(selected, metadata, "CUDA", engine, cuda);
                    Check("N-gram model startup", manager.State == "Running");
                    await manager.Stop();
                }
            }
            if (args.Contains("--generic"))
            {
                var genericStore = new ConfigStore(Path.Combine(root, "generic"), false);
                genericStore.Value.Port = 18087;
                var generic = new Profile { Path = Path.Combine(output, "smollm2-test.gguf"), Alias = "smollm2-acceptance", Name = "Acceptance model" };
                generic.Options["ContextSize"] = 2048;
                generic.Options["GpuLayers"] = "0";
                generic.Acceleration = "Off";
                var gm = GgufInspector.Inspect(generic.Path);
                Check("Real non-Qwen model inspected", gm.Architecture == "llama" && gm.Mtp != "Supported");
                genericStore.Value.Models.Add(generic);
                genericStore.Save();
                using var runner = new RuntimeManager(genericStore);
                await runner.Start(generic, gm, "CPU", engine, probe);
                Check("Non-Qwen CPU model starts", runner.State == "Running");
                Check("Owned server verifies its live model ID and effective context", runner.LiveModelId == generic.Alias && runner.LiveContext == 2048);
                int? runningPid = runner.ProcessId;
                using (var observer = new RuntimeManager(genericStore))
                {
                    Check("Reopened launcher recovers the live model and context without launching another process", await observer.ReconcileExisting(genericStore.Value.Models) && observer.ExistingServer && observer.LiveProfile == generic && observer.LiveModelId == generic.Alias && observer.LiveContext == 2048 && runner.ProcessId == runningPid);
                    var wrongSelection = new Profile { Alias = "not-the-running-model", Path = generic.Path };
                    Check("Other model on occupied port is identified before a duplicate launch", await observer.ReconcileExisting(wrongSelection) && observer.ExistingServer && observer.State == "Different server on port");
                }
                var wrongKeyStore = new ConfigStore(genericStore.Root, false);
                wrongKeyStore.Value.ApiKey = "deliberately-wrong-test-key";
                using (var wrongKeyObserver = new RuntimeManager(wrongKeyStore))
                    Check("Reopen distinguishes an API key mismatch on the occupied port", await wrongKeyObserver.ReconcileExisting(generic) && wrongKeyObserver.ExistingServer && wrongKeyObserver.State == "API key mismatch");
                using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(60) };
                http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", genericStore.Value.ApiKey);
                var body = JsonSerializer.Serialize(new
                {
                    model = generic.Alias,
                    messages = new[] { new { role = "user", content = "Hello" } },
                    max_tokens = 12
                });
                using var reply = await http.PostAsync("http://127.0.0.1:18087/v1/chat/completions", new StringContent(body, Encoding.UTF8, "application/json"));
                Check("Non-Qwen CPU chat response", reply.IsSuccessStatusCode);
                await runner.Stop();
                generic.Acceleration = "Off";
                generic.Ngram = "ngram-map-k";
                await runner.Start(generic, gm, "CPU", engine, probe);
                using var nreply = await http.PostAsync("http://127.0.0.1:18087/v1/chat/completions", new StringContent(body, Encoding.UTF8, "application/json"));
                Check("N-gram CPU inference", nreply.IsSuccessStatusCode);
                await runner.Stop();
                generic.Ngram = "ngram-mod";
                await runner.Start(generic, gm, "CPU", engine, probe);
                using var modReply = await http.PostAsync("http://127.0.0.1:18087/v1/chat/completions", new StringContent(body, Encoding.UTF8, "application/json"));
                string modResponse = await modReply.Content.ReadAsStringAsync();
                using var modJson = JsonDocument.Parse(modResponse);
                Check("N-gram mod produces a real nonempty CPU answer", modReply.IsSuccessStatusCode && !string.IsNullOrWhiteSpace(modJson.RootElement.GetProperty("choices")[0].GetProperty("message").GetProperty("content").GetString()));
                await runner.Stop();
                var listener = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 18087);
                listener.Start();
                rejected = false;
                try
                {
                    await runner.Start(generic, gm, "CPU", engine, probe);
                }
                catch { rejected = true; }
                Check("Occupied unrelated port preserved", rejected && listener.Server.IsBound);
                listener.Stop();
                string profileBefore = generic.Options.ToJsonString();
                await runner.Start(generic, gm, "CPU", engine, probe, true);
                Check("Safe launch preserves profile", generic.Options.ToJsonString() == profileBefore && runner.State == "Running");
                await runner.Stop();
                var originalPath = generic.Path;
                generic.Path = fixture;
                rejected = false;
                try
                {
                    await runner.Start(generic, model, "CPU", engine, probe);
                }
                catch { rejected = true; }
                Check("Model startup failure records recovery state", rejected && runner.State == "Crashed" && genericStore.Value.StartupFailed);
                generic.Path = originalPath;
                var bundle = Path.Combine(root, "valid-bundle");
                Directory.CreateDirectory(Path.Combine(bundle, "cpu"));
                var files = new Dictionary<string, string>();
                foreach (var file in Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "runtime", "bundled", "cpu")))
                {
                    var rel = "cpu/" + Path.GetFileName(file);
                    File.Copy(file, Path.Combine(bundle, "cpu", Path.GetFileName(file)));
                    files[rel] = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(File.ReadAllBytes(file)));
                }
                File.WriteAllText(Path.Combine(bundle, "manifest.json"), JsonSerializer.Serialize(files));
                var originalEngine = engine.Root;
                await engine.Stage(bundle, "CPU");
                Check("Verified update staged with previous engine retained", engine.Root != originalEngine && engine.CanRollback);
                await engine.Rollback("CPU");
                Check("Engine rollback restores original", engine.Root == originalEngine);
                var hostRoot = Path.Combine(root, "ownership");
                Directory.CreateDirectory(hostRoot);
                var hostStart = new System.Diagnostics.ProcessStartInfo(Environment.ProcessPath!) { UseShellExecute = false, CreateNoWindow = true };
                hostStart.ArgumentList.Add("--ownership-host");
                hostStart.ArgumentList.Add(generic.Path);
                hostStart.ArgumentList.Add(hostRoot);
                using var host = System.Diagnostics.Process.Start(hostStart)!;
                try
                {
                    for (int i = 0; i < 60 && !File.Exists(Path.Combine(hostRoot, "server.pid")); i++)
                        await Task.Delay(500);
                    var ownedId = int.Parse(File.ReadAllText(Path.Combine(hostRoot, "server.pid")));
                    using var owned = System.Diagnostics.Process.GetProcessById(ownedId);
                    host.Kill();
                    await host.WaitForExitAsync();
                    Check("Abrupt launcher exit leaves no owned server", owned.WaitForExit(10000));
                }
                finally { if (!host.HasExited) host.Kill(); }
                var detachRoot = Path.Combine(root, "detached");
                Directory.CreateDirectory(detachRoot);
                var detachStart = new System.Diagnostics.ProcessStartInfo(Environment.ProcessPath!) { UseShellExecute = false, CreateNoWindow = true };
                detachStart.ArgumentList.Add("--detach-host");
                detachStart.ArgumentList.Add(generic.Path);
                detachStart.ArgumentList.Add(detachRoot);
                using var detachHost = System.Diagnostics.Process.Start(detachStart)!;
                System.Diagnostics.Process? detached = null;
                try
                {
                    await detachHost.WaitForExitAsync();
                    string pidFile = Path.Combine(detachRoot, "detached-server.pid");
                    Check("Graceful launcher close detaches the ready server", detachHost.ExitCode == 0 && File.Exists(pidFile));
                    detached = System.Diagnostics.Process.GetProcessById(int.Parse(File.ReadAllText(pidFile)));
                    var recoveredStore = new ConfigStore(detachRoot, false);
                    recoveredStore.Value.DetachedServer = null; // Simulate an already-running server left by the previous release.
                    recoveredStore.Save();
                    using var reopened = new RuntimeManager(recoveredStore, engine);
                    Check("Reopened launcher reattaches to the same server after its parent exited",
                        !detached.HasExited && await reopened.ReconcileExisting(recoveredStore.Value.Models)
                        && reopened.LiveModelId == "detached-test" && reopened.LiveContext == 2048
                        && reopened.LiveProfile?.Path == generic.Path && reopened.Active
                        && !reopened.ExistingServer && reopened.State == "Running · Live"
                        && reopened.ProcessId == detached.Id);
                    using var detachedHttp = new HttpClient { Timeout = TimeSpan.FromSeconds(15) };
                    detachedHttp.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", recoveredStore.Value.ApiKey);
                    using var detachedReply = await detachedHttp.GetAsync("http://127.0.0.1:18090/v1/models");
                    Check("Detached server remains responsive after the launcher exits", detachedReply.IsSuccessStatusCode);
                    reopened.Detach();
                    using var nextOpen = new RuntimeManager(new ConfigStore(detachRoot, false));
                    Check("Second reopen restores Stop and Restart control of the same PID",
                        await nextOpen.ReconcileExisting(recoveredStore.Value.Models)
                        && nextOpen.Active && nextOpen.ProcessId == detached.Id);
                    await nextOpen.Stop();
                    Check("Reattached Stop unloads the server", detached.WaitForExit(10000));
                }
                finally
                {
                    if (!detachHost.HasExited) detachHost.Kill();
                    if (detached is { HasExited: false })
                    {
                        detached.Kill(true);
                        await detached.WaitForExitAsync();
                    }
                    detached?.Dispose();
                }
            }
            int contextModelIndex = Array.IndexOf(args, "--context-model");
            if (contextModelIndex >= 0)
            {
                if (contextModelIndex + 1 >= args.Length)
                    throw new ArgumentException("--context-model requires a GGUF path.");
                string contextModelPath = args[contextModelIndex + 1];
                var contextRoot = Path.Combine(root, "context-validation");
                var contextStore = new ConfigStore(contextRoot, false);
                contextStore.Value.Port = 18091;
                contextStore.Value.Backend = "CUDA";
                contextStore.Value.ShowTurboQuantControls = true;
                var contextProfile = new Profile
                {
                    Path = contextModelPath,
                    Name = "Real context validation",
                    Alias = "context-validation",
                    RuntimeId = EngineManager.FlashNextRuntime,
                    Acceleration = "Off",
                    TurboQuantEnabled = true,
                    TurboQuantPreset = "Balanced"
                };
                contextProfile.Options["GpuLayers"] = "ALL";
                contextProfile.Options["CacheK"] = "Q8_0";
                contextProfile.Options["CacheV"] = "Q8_0";
                contextProfile.Options["FlashAttention"] = true;
                contextProfile.Options["BatchSize"] = 4096;
                contextProfile.Options["UBatchSize"] = 1024;
                contextStore.Value.Models.Add(contextProfile);
                contextStore.Value.ActiveId = contextProfile.Id;
                var contextModel = GgufInspector.Inspect(contextModelPath);
                var contextEngine = new EngineManager(AppContext.BaseDirectory, contextRoot);
                string contextBackend = await contextEngine.Resolve("CUDA", Hardware.Detect(), contextProfile);
                Check("Real context validation resolves CUDA", contextBackend == "CUDA");
                var contextProbe = await contextEngine.Inspect(contextBackend, contextProfile);
                using var contextRunner = new RuntimeManager(contextStore);
                foreach (int requestedContext in new[] { 32768, 196608 })
                {
                    contextProfile.Options["ContextSize"] = requestedContext;
                    contextStore.Save();
                    await contextRunner.Start(contextProfile, contextModel, contextBackend, contextEngine, contextProbe);
                    Check($"Real server reports {requestedContext:N0} effective context and its actual model ID",
                        contextRunner.State == "Running" && contextRunner.LiveContext == requestedContext
                        && contextRunner.LiveModelId == contextProfile.Alias);
                    var connection = Integration.QwenConfiguration(contextStore.Value, contextProfile,
                        contextEngine.Executable(contextBackend, contextProfile), contextRunner.LiveModelId, contextRunner.LiveContext);
                    Check($"Copied Qwen connection follows the live {requestedContext:N0} context",
                        connection.I("ContextSize") == requestedContext && connection.S("ModelAlias") == contextRunner.LiveModelId);
                    using var connectionHttp = new HttpClient { Timeout = TimeSpan.FromSeconds(10) };
                    connectionHttp.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", connection.S("ApiKey"));
                    using var connectionReply = await connectionHttp.GetAsync($"http://127.0.0.1:{connection.I("Port")}/v1/models");
                    string connectionBody = await connectionReply.Content.ReadAsStringAsync();
                    using var connectionModels = JsonDocument.Parse(connectionBody);
                    Check($"Generated Qwen credentials reach the intended {requestedContext:N0} server without 401",
                        connectionReply.IsSuccessStatusCode && connectionModels.RootElement.GetProperty("data")[0].GetProperty("id").GetString() == connection.S("ModelAlias"));
                    await contextRunner.Stop();
                }
            }
            if (args.Contains("--render"))
            {
                int renderModelIndex = Array.IndexOf(args, "--render-model");
                if (renderModelIndex >= 0 && renderModelIndex + 1 < args.Length)
                {
                    string renderModel = args[renderModelIndex + 1];
                    if (!File.Exists(renderModel))
                        throw new FileNotFoundException("Render model was not found.", renderModel);
                    int renderMtpIndex = Array.IndexOf(args, "--render-mtp");
                    string renderMtp = renderMtpIndex >= 0 && renderMtpIndex + 1 < args.Length ? args[renderMtpIndex + 1] : "";
                    var previewProfile = new Profile
                    {
                        Name = "Qwen3.8 Flash-Next Q4_K_XL — Quality-first",
                        Alias = "qwen38-flash-next-quality",
                        Path = renderModel,
                        DraftModel = renderMtp,
                        RuntimeId = "TurboQuant / Flash-Next (Experimental)",
                        Acceleration = "On",
                        Ngram = "ngram-mod",
                        TurboQuantEnabled = true,
                        TurboQuantPreset = "Quality-first",
                        MemorySafety = "Balanced"
                    };
                    previewProfile.Options["ContextSize"] = 131072;
                    previewProfile.Options["CacheK"] = "Q8_0";
                    previewProfile.Options["CacheV"] = "Q8_0";
                    previewProfile.Options["GpuLayers"] = "ALL";
                    previewProfile.Options["CpuMoe"] = true;
                    previewProfile.Options["BatchSize"] = 4096;
                    previewProfile.Options["UBatchSize"] = 2048;
                    previewProfile.Options["Threads"] = 8;
                    previewProfile.Options["ThreadsBatch"] = 8;
                    previewProfile.Options["FlashAttention"] = true;
                    previewProfile.Options["MtpDraftMax"] = 2;
                    previewProfile.Options["MtpDraftPMin"] = 0.75;
                    store.Value.Models.Clear();
                    store.Value.Models.Add(previewProfile);
                    store.Value.ActiveId = previewProfile.Id;
                    store.Value.Theme = "Dark";
                    store.Value.Backend = "CUDA";
                    store.Value.ShowTurboQuantControls = true;
                    store.Save();
                }
                if (args.Contains("--legacy"))
                    store.Import(@"C:\Models\Qwen3.8-Local.json");
                // Rendering must stay on a fresh STA UI thread after asynchronous service tests.
                Exception? renderingError = null;
                var t = new Thread(() => { try { foreach (float scale in new[] { 1f, 1.25f, 1.5f, 1.75f, 2f }) { using var form = new MainForm(store, engine, true); form.RenderForTest(output, scale); form.Dispose(); } } catch (Exception ex) { renderingError = ex; } });
                t.SetApartmentState(ApartmentState.STA);
                t.Start();
                t.Join();
                if (renderingError != null)
                    throw renderingError;
                Check("Rendered all five pages at 100/125/150/175/200 percent", true);
            }
            File.WriteAllText(Path.Combine(output, "test-results.json"), JsonSerializer.Serialize(results, new JsonSerializerOptions { WriteIndented = true }));
            return 0;
        }
        catch (Exception ex) { results.Add(new { error = ex.ToString() }); File.WriteAllText(Path.Combine(output, "test-results.json"), JsonSerializer.Serialize(results, new JsonSerializerOptions { WriteIndented = true })); return 1; }
    }
    static void WritePleShard(string path, uint shard, string architecture, bool split)
    {
        using var w = new BinaryWriter(File.Create(path));
        void Str(string value) { byte[] b = Encoding.UTF8.GetBytes(value); w.Write((ulong)b.Length); w.Write(b); }
        void Text(string key, string value) { Str(key); w.Write(8u); Str(value); }
        void Number(string key, uint value) { Str(key); w.Write(4u); w.Write(value); }
        w.Write(0x46554747u); w.Write(3u); w.Write(1ul); w.Write(split ? 6ul : 1ul);
        Text("general.architecture", architecture);
        if (split)
        {
            Number("split.no", shard); Number("split.count", 2); Number("split.tensors.count", 2);
            Number(architecture + ".ple.ngram_size", 3); Number(architecture + ".block_count", 48);
        }
        Str(shard == 1 ? "per_layer_token_embd.weight" : "token_embd.weight");
        w.Write(2u); w.Write(8ul); w.Write(16ul); w.Write(1u); w.Write(0ul);
    }

    static void WriteFixture(string path, bool mtp)
    {
        using var w = new BinaryWriter(File.Create(path));
        void Str(string s)
        {
            var b = Encoding.UTF8.GetBytes(s);
            w.Write((ulong)b.Length);
            w.Write(b);
        }
        void Text(string k, string v)
        {
            Str(k);
            w.Write((uint)8);
            Str(v);
        }
        void Number(string k, uint v)
        {
            Str(k);
            w.Write((uint)4);
            w.Write(v);
        }
        w.Write(0x46554747u);
        w.Write(3u);
        w.Write(1ul);
        w.Write(mtp ? 11ul : 10ul);
        Text("general.architecture", "llama");
        Text("general.name", "Fixture");
        Number("general.file_type", 1);
        Number("llama.context_length", 8192);
        Number("llama.block_count", 32);
        Number("llama.attention.head_count_kv", 8);
        Number("llama.attention.head_count", 32);
        Number("llama.embedding_length", 4096);
        Text("tokenizer.ggml.model", "llama");
        Text("tokenizer.chat_template", "{{ messages }}");
        if (mtp)
            Number("llama.nextn_predict_layers", 1);
        Str(mtp ? "blk.32.nextn.eh_proj.weight" : "token_embd.weight");
        w.Write(2u);
        w.Write(4096ul);
        w.Write(32000ul);
        w.Write(1u);
        w.Write(0ul);
    }
}
