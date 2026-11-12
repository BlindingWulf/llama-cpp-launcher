using System.Diagnostics;
using System.Text.Json;
using Microsoft.Win32;

namespace LlamaLauncher;
public sealed class MainForm : Form
{
    readonly ConfigStore store; readonly EngineManager engine; readonly RuntimeManager runtime;
    readonly bool testMode;
    protected override bool ShowWithoutActivation => testMode;
    Hardware hardware = new(); ModelInfo? info; Probe? probe; string backend = "Detecting…"; bool loading = true, busy, closing, unsaved, restartRequired;
    readonly ThemedComboBox models = new(), theme = new(), acceleration = new(), cacheK = new(), cacheV = new(), gpu = new(), backendChoice = new(), runtimeChoice = new(), effort = new(), ngram = new(), memorySafety = new(), customAction = new(), defaultMemorySafety = new(), turboPreset = new(), turboK = new(), turboV = new();
    readonly ThemedNumericUpDown llamaParallel = new(), polyParallel = new(), context = new(), threads = new(), batch = new(), ubatch = new(), draft = new(), draftPMin = new(), temperature = new(), cpuMoeLayers = new(), workingSetLimit = new(), port = new(), customVramReserve = new(), customRamReserve = new();
    readonly CheckBox ramKv = new() { Text = "llama.cpp: context cache in RAM", AutoSize = true };
    readonly CheckBox thinking = new() { Text = "Thinking enabled", AutoSize = true }, flash = new() { Text = "Flash Attention", AutoSize = true }, cpuMoe = new() { Text = "Use hybrid MoE placement", AutoSize = true }, moeCache = new() { Text = "Dynamic GPU expert cache", AutoSize = true }, draftSampling = new() { Text = "Probabilistic draft verification", AutoSize = true }, turboEnabled = new() { Text = "Use TurboQuant for this model", AutoSize = true }, showTurbo = new() { Text = "Show TurboQuant controls (Experimental)", AutoSize = true }, lan = new() { Text = "Allow connections from the local network", AutoSize = true }, autoCheck = new() { Text = "Check engine releases when opening About", AutoSize = true };
    readonly TextBox custom = new(), projector = new(), template = new(), draftModel = new(), key = new() { UseSystemPasswordChar = true }, modelFolder = new();
    // Experimental PolyStrata engine switch (PolyStrata.cs); off by default.
    readonly CheckBox showPoly = new() { Text = "Enable PolyStrata engine", AutoSize = true };
    readonly TextBox polyRoot = new() { Width = 360 }, basaltRoot = new() { Width = 360 }, basaltPack = new() { Width = 360 };
    readonly ThemedComboBox engineQuick = new();   // footer llama.cpp / PolyStrata switch for PolyStrata-capable models
    readonly Label polyVersion = new() { AutoSize = true, Text = "PolyStrata version: not checked" };
    // Ollama-compatible API on its own port (Ollama.cs); the footer switch and the Network page share one setting.
    readonly CheckBox ollama = new() { Text = $"Ollama API on port {Ollama.Port} (starts at sign-in while on)", AutoSize = true }, ollamaQuick = new() { Text = "Ollama API", AutoSize = true, Margin = new Padding(3, 8, 10, 0) }, ollamaTailnet = new() { Text = "Share it on my Tailscale network", AutoSize = true }, ollamaRequireKey = new() { Text = "Require an API key (for apps that can send one)", AutoSize = true }, ollamaDebug = new() { Text = "Debug log (only while troubleshooting; never chat text)", AutoSize = true };
    readonly TextBox ollamaKey = new() { UseSystemPasswordChar = true, ReadOnly = true };
    readonly Label ollamaStatus = Label("Ollama API: off");
    readonly System.Windows.Forms.Timer ollamaTimer = new() { Interval = 5000 };
    bool ollamaSyncing, ollamaRefreshing; Ollama.Tailnet? tailnet; DateTime ollamaRestarted;
    readonly CompactTrackBar contextSlider = new(), cacheKSlider = new(), cacheVSlider = new();
    readonly Label hardwareText = Label("Detecting hardware…"), modelTitle = Label("Add a GGUF to begin", 11.5f), modelDetails = Secondary(""), memory = Label(""), compatibility = Secondary(""), compatibilitySummary = Secondary(""), placement = Secondary("CPU placement: Unknown"), accelerationSummary = Secondary("Acceleration: Detecting…"), effectiveCache = Secondary("Effective cache: ordinary K/V settings"), runtimeSummary = Secondary("Runtime: Bundled"), status = Label("Stopped"), network = Label(""), version = Label("Checking bundled engine…"), updateStatus = Label(""), notice = Secondary(""), contextHint = Secondary("");
    readonly TextBox logs = new() { Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Both, WordWrap = false, Dock = DockStyle.Fill };
    readonly ThemedTabControl tabs = new() { Dock = DockStyle.Fill }; readonly ToolTip tips = new() { AutoPopDelay = 12000, InitialDelay = 350, ReshowDelay = 100, OwnerDraw = true };
    readonly List<Button> mutationButtons = new(); readonly List<InfoButton> helpButtons = new(); readonly System.Windows.Forms.Timer timer = new() { Interval = 1200 };
    readonly Panel customMemoryPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top }, turboPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top }, turboCustomPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top }, mtpPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top }, ngramPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top }, compatibilityPanel = new() { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top };
    readonly int[] cacheStops = { 0, 1, 2, 3, 4, 5, 6, 7, 8 };
    internal static readonly string[] SupportedCacheTypes = { "F32", "F16", "BF16", "Q8_0", "Q5_1", "Q5_0", "Q4_1", "Q4_0", "IQ4_NL" };
    readonly string[] cacheTypes = SupportedCacheTypes;
    List<int> contextStops = new();
    Button start = null!, stop = null!, restart = null!, save = null!, compatibilityToggle = null!;
    Button installUpdateButton = null!;
    Button releaseNotesButton = null!;
    EngineUpdateCheck? checkedEngineUpdate;
    bool suppressAutoUpdateCheck, updateCheckRunning;
    HelpPopover? helpPopover, policyPopover;
    Color windowColor, surfaceColor, inputColor, borderColor, foregroundColor, secondaryColor, accentColor, positiveColor, cautionColor, dangerColor;
    Profile? Selected => models.SelectedItem as Profile;
    public MainForm(ConfigStore store, EngineManager engine, bool testMode = false)
    {
        this.store = store;
        this.engine = engine;
        this.testMode = testMode;
        runtime = new(store, engine);
        Text = "llama.cpp Launcher";
        Font = new Font("Segoe UI", 9.75f);
        AutoScaleMode = AutoScaleMode.Dpi;
        MinimumSize = new Size(700, 600);
        RestoreWindowPlacement();
        Icon = Icon.ExtractAssociatedIcon(Environment.ProcessPath!) ?? SystemIcons.Application;
        var root = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 4, Padding = new Padding(16, 12, 16, 12) };
        root.ColumnStyles.Add(new(SizeType.Percent, 100));
        root.RowStyles.Add(new(SizeType.AutoSize));
        root.RowStyles.Add(new(SizeType.AutoSize));
        root.RowStyles.Add(new(SizeType.Percent, 100));
        root.RowStyles.Add(new(SizeType.AutoSize));
        Controls.Add(root);
        var header = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 3, Margin = new Padding(0, 0, 0, 2) };
        header.ColumnStyles.Add(new(SizeType.AutoSize));
        header.ColumnStyles.Add(new(SizeType.Percent, 100));
        header.ColumnStyles.Add(new(SizeType.AutoSize));
        var title = Label("llama.cpp Launcher", 15.5f);
        title.Margin = new Padding(0, 1, 0, 2);
        header.Controls.Add(title, 0, 0);
        theme.AccessibleName = "Theme";
        var headerActions = new TableLayoutPanel { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, ColumnCount = 2, RowCount = 1, Margin = Padding.Empty, Anchor = AnchorStyles.Right };
        headerActions.ColumnStyles.Add(new(SizeType.AutoSize));
        headerActions.ColumnStyles.Add(new(SizeType.AutoSize));
        headerActions.Controls.Add(Combo(theme, new[] { "Dark", "Light", "System" }, width: 104), 0, 0);
        headerActions.Controls.Add(Button("Updates", OpenUpdates), 1, 0);
        header.Controls.Add(headerActions, 2, 0);
        root.Controls.Add(header, 0, 0);
        hardwareText.Margin = new Padding(0, 0, 0, 7);
        root.Controls.Add(hardwareText, 0, 1);
        root.Controls.Add(tabs, 0, 2);
        var footer = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, RowCount = 2, ColumnCount = 1, Margin = new Padding(0, 7, 0, 0) };
        var actions = Flow();
        start = Button("Start", async () => await Start(false));
        restart = Button("Restart", async () => { await runtime.Stop(); _ = CleanVisionCache(afterStop: true); await Start(false); });
        stop = Button("Stop / Unload", async () => await Run(async () =>
        {
            if (!runtime.Active && runtime.CanStopExisting)
            {
                // A server for one of these models that this launcher did not start (a script or another tool may rely on it).
                if (MessageBox.Show(this, $"{runtime.LiveProfile!.Name} is running on port {store.Value.Port}, but this launcher did not start it. A script or another tool may be using it.\n\nStop it anyway?",
                    "Stop server", MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes)
                    return;
                await runtime.StopExisting();
                notice.Text = "";
            }
            else
                await runtime.Stop();
            _ = CleanVisionCache(afterStop: true);
            hardware = await Task.Run(Hardware.Detect); UpdateHardwareText(); RefreshEstimates(); UpdateStatus();
        }));
        save = Button("Save", () => Save());
        Combo(engineQuick, new[] { "llama.cpp", "PolyStrata", "Basalt" }, width: 118);
        engineQuick.AccessibleName = "Engine";
        engineQuick.Visible = false;
        tips.SetToolTip(engineQuick, "Engine for this model. PolyStrata is offered for the MoE models it supports while it is enabled under Advanced; switching keeps the same port, context and KV cache settings.");
        engineQuick.SelectedIndexChanged += async (_, _) =>
        {
            if (loading || Selected == null)
                return;
            loading = true;
            runtimeChoice.SelectedItem = engineQuick.Text == "PolyStrata" ? PolyStrata.Runtime : engineQuick.Text == "Basalt" ? Basalt.Runtime : EngineManager.BundledRuntime;
            loading = false;
            await Run(ChangeRuntime);
            SyncEngineQuick();
        };
        tips.SetToolTip(ollamaQuick, $"Ollama's API on port {Ollama.Port} for apps that only accept Ollama. It answers with the loaded model through this server, whose own port and API stay as they are. Details on the Network page.");
        actions.Controls.AddRange(new Control[] { start, restart, stop, save, engineQuick, ollamaQuick, status });
        footer.Controls.Add(actions, 0, 0);
        footer.Controls.Add(notice, 0, 1);
        root.Controls.Add(footer, 0, 3);
        BuildModel();
        BuildAdvanced();
        BuildNetwork();
        BuildDiagnostics();
        BuildAbout();
        tips.Popup += SizeToolTip;
        tips.Draw += DrawToolTip;
        theme.SelectedItem = store.Value.Theme;
        theme.SelectedIndexChanged += (_, _) => { store.Value.Theme = theme.Text; ApplyTheme(); if (!loading) store.Save(); };
        models.SelectedIndexChanged += async (_, _) => { if (loading) return; await SelectModel(); };
        foreach (var c in new Control[] { llamaParallel, polyParallel, threads, batch, ubatch, draft, draftPMin, temperature, cpuMoeLayers, workingSetLimit, port, customVramReserve, customRamReserve })
            ((NumericUpDown)c).ValueChanged += (_, _) => Changed();
        context.ValueChanged += (_, _) => { if (!loading) { SyncContextSlider(); Changed(); } };
        foreach (var c in new[] { gpu, acceleration, effort, ngram, customAction, turboPreset, turboK, turboV })
            c.SelectedIndexChanged += (_, _) => Changed();
        cacheK.SelectedIndexChanged += (_, _) => CacheChanged(cacheK, cacheKSlider);
        cacheV.SelectedIndexChanged += (_, _) => CacheChanged(cacheV, cacheVSlider);
        cacheK.SelectionChangeCommitted += (_, _) => CacheChanged(cacheK, cacheKSlider);
        cacheV.SelectionChangeCommitted += (_, _) => CacheChanged(cacheV, cacheVSlider);
        memorySafety.SelectedIndexChanged += MemorySafetyChanged;
        memorySafety.SelectionChangeCommitted += (_, _) => ShowPolicyNotice(memorySafety, memorySafety.Text, false);
        defaultMemorySafety.SelectedIndexChanged += DefaultMemorySafetyChanged;
        defaultMemorySafety.SelectionChangeCommitted += (_, _) => ShowPolicyNotice(defaultMemorySafety, defaultMemorySafety.Text, true);
        gpu.TextChanged += (_, _) => Changed();
        thinking.CheckedChanged += (_, _) => Changed();
        flash.CheckedChanged += (_, _) => Changed();
        ramKv.CheckedChanged += (_, _) => Changed();
        cpuMoe.CheckedChanged += (_, _) => Changed();
        moeCache.CheckedChanged += (_, _) => Changed();
        draftSampling.CheckedChanged += (_, _) => Changed();
        turboEnabled.CheckedChanged += (_, _) => Changed();
        showTurbo.CheckedChanged += ShowTurboChanged;
        showPoly.CheckedChanged += ShowPolyChanged;
        polyRoot.Leave += (_, _) => { if (!loading && store.Value.PolyStrataRoot != polyRoot.Text.Trim()) { store.Value.PolyStrataRoot = polyRoot.Text.Trim(); store.Save(); } };
        basaltRoot.Leave += (_, _) => { if (!loading && store.Value.BasaltRoot != basaltRoot.Text.Trim()) { store.Value.BasaltRoot = basaltRoot.Text.Trim(); store.Save(); } };
        basaltPack.Leave += (_, _) => { if (!loading && Selected != null && Selected.BasaltPack != basaltPack.Text.Trim()) { Selected.BasaltPack = basaltPack.Text.Trim(); store.Save(); } };
        lan.CheckedChanged += (_, _) => Changed();
        foreach (var box in new[] { custom, projector, template, draftModel, modelFolder })
            box.TextChanged += (_, _) => Changed();
        contextSlider.ValueChanged += (_, _) => { if (!loading && contextStops.Count > 0) context.Value = Math.Clamp(contextStops[contextSlider.Value], (int)context.Minimum, (int)context.Maximum); };
        cacheKSlider.ValueChanged += (_, _) => { if (!loading) cacheK.SelectedItem = cacheTypes[cacheKSlider.Value]; };
        cacheVSlider.ValueChanged += (_, _) => { if (!loading) cacheV.SelectedItem = cacheTypes[cacheVSlider.Value]; };
        cacheKSlider.ValueCommitted += (_, _) => CacheChanged(cacheK, cacheKSlider);
        cacheVSlider.ValueCommitted += (_, _) => CacheChanged(cacheV, cacheVSlider);
        runtime.Changed += () => { if (IsHandleCreated && !IsDisposed) BeginInvoke(() => { UpdateStatus(); if (Selected != null && info != null) RefreshEstimates(); }); };
        timer.Tick += (_, _) => { UpdateStatus(); if (tabs.SelectedIndex == 3) { var current = runtime.LogText; if (logs.Text != current) { logs.Text = current; logs.SelectionStart = logs.TextLength; logs.ScrollToCaret(); } } };
        timer.Start();
        if (!testMode)
            Shown += async (_, _) => await Initialize();
        FormClosing += OnClosing;
        HandleCreated += (_, _) => ApplyTheme();
        ApplyTheme();
    }
    static Label Label(string text, float size = 9.75f) => new() { Text = text, UseMnemonic = false, AutoSize = true, Font = new Font("Segoe UI", size, size > 11 ? FontStyle.Bold : FontStyle.Regular), Margin = new Padding(0, 3, 0, 4), Dock = DockStyle.Top };
    static Label Secondary(string text) => new() { Text = text, UseMnemonic = false, AutoSize = true, Font = new Font("Segoe UI", 9f), Margin = new Padding(0, 3, 0, 4), Dock = DockStyle.Top };
    static Label Section(string text) => new() { Text = text, UseMnemonic = false, AutoSize = true, Font = new Font("Segoe UI Semibold", 11.25f), Margin = new Padding(0, 9, 0, 3), Dock = DockStyle.Top };
    static FlowLayoutPanel Flow(params Control[] controls)
    {
        var p = new FlowLayoutPanel { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top, WrapContents = true, Margin = new Padding(0, 2, 0, 2) };
        p.Controls.AddRange(controls);
        return p;
    }
    Button Button(string text, Action action)
    {
        var b = new ThemedButton { Text = text, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, MinimumSize = new Size(0, 30), Padding = new Padding(10, 4, 10, 4), Margin = new Padding(0, 2, 7, 2), FlatStyle = FlatStyle.Flat };
        b.Click += (_, _) => { try { action(); } catch (Exception ex) { ShowError(ex); } };
        return b;
    }
    Button Button(string text, Func<Task> action)
    {
        return Button(text, () => { _ = Run(action); });
    }
    ComboBox Combo(ComboBox c, IEnumerable<string> items, bool editable = false, int width = 150)
    {
        c.DropDownStyle = editable ? ComboBoxStyle.DropDown : ComboBoxStyle.DropDownList;
        c.FlatStyle = FlatStyle.Flat;
        c.Items.AddRange(items.Cast<object>().ToArray());
        c.DrawMode = DrawMode.OwnerDrawFixed;
        c.DrawItem += (_, e) =>
        {
            if (e.Index < 0) return;
            bool closedControl = (e.State & DrawItemState.ComboBoxEdit) != 0;
            bool highlighted = !closedControl && (e.State & DrawItemState.Selected) != 0;
            using var bg = new SolidBrush(highlighted ? accentColor : c.BackColor);
            e.Graphics.FillRectangle(bg, e.Bounds);
            TextRenderer.DrawText(e.Graphics, c.GetItemText(c.Items[e.Index]), c.Font, e.Bounds, c.ForeColor,
                TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.EndEllipsis);
        };
        c.Width = width;
        c.MinimumSize = new Size(width, c.MinimumSize.Height);
        c.IntegralHeight = false;
        c.DropDownHeight = 240;
        c.Margin = new Padding(0, 2, 7, 2);
        c.DropDownClosed += (_, _) =>
        {
            if (c.DropDownStyle == ComboBoxStyle.DropDown)
            {
                c.SelectionStart = c.Text.Length;
                c.SelectionLength = 0;
            }
        };
        void ClearEditableSelection()
        {
            if (c.DropDownStyle == ComboBoxStyle.DropDown && c.IsHandleCreated)
            {
                c.SelectionStart = c.Text.Length;
                c.SelectionLength = 0;
            }
        }
        c.Enter += (_, _) => BeginInvoke(ClearEditableSelection);
        c.Leave += (_, _) => ClearEditableSelection();
        c.SelectionChangeCommitted += (_, _) => BeginInvoke(ClearEditableSelection);
        return c;
    }
    NumericUpDown Num(NumericUpDown n, int min, int max)
    {
        n.Minimum = min;
        n.Maximum = max;
        n.ThousandsSeparator = n != port;
        n.Width = 82;
        n.Margin = new Padding(0, 2, 4, 2);
        return n;
    }
    TableLayoutPanel Page(string name)
    {
        var page = new TabPage(name) { Padding = new Padding(10) };
        tabs.TabPages.Add(page);
        var scroll = new ThemedScrollHost { Dock = DockStyle.Fill };
        page.Controls.Add(scroll);
        var stack = new TableLayoutPanel { ColumnCount = 1, Dock = DockStyle.Top, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Padding = new Padding(3, 1, 8, 8) };
        stack.ColumnStyles.Add(new(SizeType.Percent, 100));
        scroll.SetContent(stack);
        stack.Layout += (_, _) => WrapLabels(stack);
        return stack;
    }
    static void WrapLabels(Control parent)
    {
        foreach (Control c in parent.Controls)
        {
            if (c is Label { Tag: "SingleLineFieldLabel" })
                continue;
            if (c is Label l)
                l.MaximumSize = new Size(Math.Max(100, parent.ClientSize.Width - l.Margin.Horizontal - 10), 0);
            else if (c is FlowLayoutPanel flow)
                // Auto-sized flow rows otherwise keep the preferred width of a
                // long dynamic sentence (notably Flash-Next CPU-MoE placement)
                // and force sibling rows beyond a narrow two-column page.
                flow.MaximumSize = new Size(Math.Max(100, parent.ClientSize.Width - flow.Margin.Horizontal - 10), 0);
            else
                WrapLabels(c);
        }
    }
    static void Add(TableLayoutPanel stack, Control c)
    {
        int row = stack.RowCount++;
        stack.RowStyles.Add(new(SizeType.AutoSize));
        stack.Controls.Add(c, 0, row);
        c.Dock = DockStyle.Top;
    }
    void Row(TableLayoutPanel stack, string title, Control control, string? help = null)
    {
        var row = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, ColumnCount = 2, RowCount = 1, Margin = new Padding(0, 2, 0, 2) };
        row.RowStyles.Add(new(SizeType.AutoSize));
        row.ColumnStyles.Add(new(SizeType.Absolute, 160));
        row.ColumnStyles.Add(new(SizeType.Percent, 100));
        var caption = help == null ? (Control)Label(title) : Flow(Label(title), Info(help));
        row.Controls.Add(caption, 0, 0);
        if (control is TextBox)
            control.Dock = DockStyle.Fill;
        else
            control.Anchor = AnchorStyles.Left;
        if (string.IsNullOrWhiteSpace(control.AccessibleName))
            control.AccessibleName = title;
        row.Controls.Add(control, 1, 0);
        Add(stack, row);
    }
    InfoButton Info(string text)
    {
        var b = new InfoButton(text);
        b.Click += (_, _) => ShowHelp(b, text);
        tips.SetToolTip(b, ShortHelp(text));
        helpButtons.Add(b);
        return b;
    }
    void ConfigureSlider(CompactTrackBar bar, string accessibleName)
    {
        bar.AccessibleName = accessibleName;
        bar.Minimum = 0;
        bar.Maximum = 1;
    }
    void ConfigureCacheSlider(CompactTrackBar bar, string accessibleName)
    {
        ConfigureSlider(bar, accessibleName);
        bar.Maximum = cacheStops.Length - 1;
    }
    void SliderRow(TableLayoutPanel stack, string title, Control sliderControl, Control exact, string? help = null)
    {
        var row = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2, RowCount = 2, Margin = new Padding(0, 1, 0, 2) };
        row.ColumnStyles.Add(new(SizeType.Percent, 100));
        row.ColumnStyles.Add(new(SizeType.Absolute, 118));
        row.RowStyles.Add(new(SizeType.AutoSize));
        row.RowStyles.Add(new(SizeType.AutoSize));
        var caption = help == null ? (Control)Label(title) : Flow(Label(title), Info(help));
        row.Controls.Add(caption, 0, 0);
        exact.Anchor = AnchorStyles.Top | AnchorStyles.Left;
        row.Controls.Add(exact, 1, 0);
        sliderControl.Dock = DockStyle.Fill;
        sliderControl.Margin = new Padding(0, 0, 7, 0);
        row.Controls.Add(sliderControl, 0, 1);
        row.SetColumnSpan(sliderControl, 2);
        Add(stack, row);
    }
    Control Field(string title, Control control, string? help = null)
    {
        var field = new TableLayoutPanel { AutoSize = false, Height = 32, Dock = DockStyle.Fill, ColumnCount = 2, Margin = Padding.Empty };
        field.ColumnStyles.Add(new(SizeType.Absolute, title == "UBatch" ? 68 : 60));
        field.ColumnStyles.Add(new(SizeType.Percent, 100));
        field.Controls.Add(help == null ? FieldLabel(title) : Flow(FieldLabel(title), Info(help)), 0, 0);
        if (string.IsNullOrWhiteSpace(control.AccessibleName))
            control.AccessibleName = title;
        control.Anchor = AnchorStyles.Left;
        field.Controls.Add(control, 1, 0);
        return field;
    }
    static Label FieldLabel(string text) => new()
    {
        Text = text,
        UseMnemonic = false,
        AutoSize = false,
        AutoEllipsis = true,
        Dock = DockStyle.Fill,
        TextAlign = ContentAlignment.MiddleLeft,
        Font = new Font("Segoe UI", 9.75f),
        Margin = Padding.Empty,
        Tag = "SingleLineFieldLabel"
    };
    static Control Field(Control control)
    {
        var field = new Panel { AutoSize = true, Dock = DockStyle.Fill, Margin = Padding.Empty };
        control.Location = new Point(0, 4);
        field.Controls.Add(control);
        return field;
    }
    void PairRow(TableLayoutPanel stack, Control left, Control right)
    {
        var row = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = false, Height = 34, ColumnCount = 2, Margin = new Padding(0, 1, 0, 1) };
        row.ColumnStyles.Add(new(SizeType.Percent, 50));
        row.ColumnStyles.Add(new(SizeType.Percent, 50));
        row.Controls.Add(left, 0, 0);
        row.Controls.Add(right, 1, 0);
        Add(stack, row);
    }
    void BuildCustomMemoryPanel()
    {
        customVramReserve.DecimalPlaces = customRamReserve.DecimalPlaces = 1;
        customVramReserve.Increment = customRamReserve.Increment = 0.5m;
        customVramReserve.Maximum = 128;
        customRamReserve.Maximum = 1024;
        customVramReserve.Width = customRamReserve.Width = 100;
        Combo(customAction, MemoryPolicies.CustomActions, width: 120);
        var stack = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1, Padding = new Padding(0, 2, 0, 4), Margin = Padding.Empty };
        customVramReserve.AccessibleName = "Custom VRAM reserve in GiB";
        customRamReserve.AccessibleName = "Custom RAM reserve in GiB";
        customAction.AccessibleName = "Custom over-budget action";
        tips.SetToolTip(customAction, "Warn allows the launch with a visible warning. Confirm asks once at launch. Block refuses the launch until the configuration or policy changes.");
        PairRow(stack, Field("VRAM", customVramReserve), Field("RAM", customRamReserve));
        Add(stack, Field("Action", customAction));
        customMemoryPanel.Controls.Add(stack);
    }
    void BuildTurboQuantPanel()
    {
        var stack = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1, Padding = new Padding(0, 2, 0, 5), Margin = Padding.Empty };
        Add(stack, Section("TurboQuant KV cache (Experimental)"));
        Add(stack, Flow(turboEnabled, Info("TurboQuant is a native CUDA KV-cache codec. It compresses the attention cache after writing it, which can save substantial VRAM at long context. It does not change or requantize the model weights. Quality-first keeps K at Q8 and uses Turbo4 for V; more aggressive compression can reduce output quality and must be validated for each model.")));
        Combo(turboPreset, new[] { "Quality-first", "Balanced", "Memory saver", "Custom" }, width: 150);
        Row(stack, "Preset", turboPreset, "Quality-first uses Q8 K + Turbo4 V. Balanced uses Turbo4/Turbo4. Memory saver uses Turbo4 K + Turbo3 V on supported models, so it uses less cache memory than Balanced. Flash-Next cannot compress its indexer K cache, so Memory saver uses Q8 K + Turbo3 V there. Turbo3 remains experimental until measured on this model. Custom exposes only codecs provided by the pinned native runtime.");
        var customStack = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1, Margin = Padding.Empty };
        Combo(turboK, new[] { "Q8_0", "Turbo4", "Turbo3" }, width: 110);
        Combo(turboV, new[] { "Q8_0", "Turbo4", "Turbo3" }, width: 110);
        PairRow(customStack, Field("K cache", turboK), Field("V cache", turboV));
        turboCustomPanel.Controls.Add(customStack);
        Add(stack, turboCustomPanel);
        // This sentence is intentionally long. A normal AutoSize label makes
        // the nested table demand its full unwrapped width and overflow the
        // Context column at the supported 700 px window. Give it a bounded
        // two-line region so Dock can follow the actual column width.
        effectiveCache.AutoSize = false;
        effectiveCache.Height = 38;
        Add(stack, effectiveCache);
        turboPanel.Controls.Add(stack);
    }
    static string ShortHelp(string text)
    {
        int end = text.IndexOfAny(new[] { '.', '\r', '\n' });
        string shortText = end >= 0 ? text[..Math.Min(end + 1, 180)] : text;
        return shortText.Length > 180 ? shortText[..177] + "…" : shortText;
    }
    void ShowHelp(InfoButton source, string text)
    {
        helpPopover?.Close();
        var screen = Screen.FromControl(source).WorkingArea;
        var anchor = source.PointToScreen(new Point(0, source.Height));
        helpPopover = new HelpPopover(text, Font, surfaceColor, foregroundColor, borderColor, screen, anchor);
        helpPopover.FormClosed += (_, _) => helpPopover = null;
        helpPopover.Show(this);
        helpPopover.Activate();
    }
    void SizeToolTip(object? sender, PopupEventArgs e)
    {
        if (e.AssociatedControl == null)
            return;
        var work = Screen.FromControl(e.AssociatedControl).WorkingArea;
        int width = Math.Max(180, Math.Min(360, work.Width - 24));
        var measured = TextRenderer.MeasureText(tips.GetToolTip(e.AssociatedControl), Font, new Size(width - 16, Math.Min(240, work.Height / 2)), TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);
        e.ToolTipSize = new Size(Math.Min(width, measured.Width + 16), Math.Min(work.Height - 24, measured.Height + 12));
    }
    void DrawToolTip(object? sender, DrawToolTipEventArgs e)
    {
        using var background = new SolidBrush(surfaceColor);
        using var border = new Pen(borderColor);
        e.Graphics.FillRectangle(background, e.Bounds);
        e.Graphics.DrawRectangle(border, 0, 0, e.Bounds.Width - 1, e.Bounds.Height - 1);
        TextRenderer.DrawText(e.Graphics, e.ToolTipText, Font, Rectangle.Inflate(e.Bounds, -8, -5), foregroundColor, TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);
    }
    void BuildModel()
    {
        var page = Page("Model");
        Combo(models, Array.Empty<string>(), width: 420);
        var add = Button("Add", () => BrowseModel());
        var remove = Button("Remove", () => RemoveModel());
        mutationButtons.AddRange(new[] { add, remove });
        var modelRow = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 3, Margin = new Padding(0, 0, 0, 2) };
        modelRow.ColumnStyles.Add(new(SizeType.Percent, 100));
        modelRow.ColumnStyles.Add(new(SizeType.AutoSize));
        modelRow.ColumnStyles.Add(new(SizeType.AutoSize));
        models.Dock = DockStyle.Fill;
        modelRow.Controls.Add(models, 0, 0);
        modelRow.Controls.Add(add, 1, 0);
        modelRow.Controls.Add(remove, 2, 0);
        Add(page, modelRow);
        Add(page, modelDetails);
        var essentials = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2, Margin = Padding.Empty };
        essentials.ColumnStyles.Add(new(SizeType.Percent, 52));
        essentials.ColumnStyles.Add(new(SizeType.Percent, 48));
        var memoryColumn = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1, Margin = new Padding(0, 0, 8, 0) };
        var performanceColumn = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1, Margin = new Padding(8, 0, 0, 0) };
        essentials.Controls.Add(memoryColumn, 0, 0);
        essentials.Controls.Add(performanceColumn, 1, 0);
        Add(page, essentials);
        bool essentialsStacked = false;
        bool arrangingEssentials = false;
        void ArrangeEssentials()
        {
            if (arrangingEssentials || page.ClientSize.Width <= 0)
                return;
            bool stackColumns = page.ClientSize.Width < 700;
            if (stackColumns == essentialsStacked)
                return;
            arrangingEssentials = true;
            essentials.SuspendLayout();
            try
            {
                essentialsStacked = stackColumns;
                essentials.ColumnStyles.Clear();
                essentials.RowStyles.Clear();
                if (stackColumns)
                {
                    essentials.ColumnCount = 1;
                    essentials.RowCount = 2;
                    essentials.ColumnStyles.Add(new(SizeType.Percent, 100));
                    essentials.RowStyles.Add(new(SizeType.AutoSize));
                    essentials.RowStyles.Add(new(SizeType.AutoSize));
                    essentials.SetCellPosition(memoryColumn, new TableLayoutPanelCellPosition(0, 0));
                    essentials.SetCellPosition(performanceColumn, new TableLayoutPanelCellPosition(0, 1));
                    memoryColumn.Margin = Padding.Empty;
                    performanceColumn.Margin = new Padding(0, 8, 0, 0);
                }
                else
                {
                    essentials.ColumnCount = 2;
                    essentials.RowCount = 1;
                    essentials.ColumnStyles.Add(new(SizeType.Percent, 52));
                    essentials.ColumnStyles.Add(new(SizeType.Percent, 48));
                    essentials.RowStyles.Add(new(SizeType.AutoSize));
                    essentials.SetCellPosition(memoryColumn, new TableLayoutPanelCellPosition(0, 0));
                    essentials.SetCellPosition(performanceColumn, new TableLayoutPanelCellPosition(1, 0));
                    memoryColumn.Margin = new Padding(0, 0, 8, 0);
                    performanceColumn.Margin = new Padding(8, 0, 0, 0);
                }
            }
            finally
            {
                essentials.ResumeLayout(true);
                arrangingEssentials = false;
            }
        }
        page.SizeChanged += (_, _) => ArrangeEssentials();
        Add(memoryColumn, Section("Context & memory"));
        Num(context, 256, 1048576);
        ConfigureSlider(contextSlider, "Context tokens");
        SliderRow(memoryColumn, "Context", contextSlider, context, "Exact imported values are preserved. Slider stops use readable context landmarks; model limits and memory recommendations are shown separately.");
        Combo(cacheK, cacheTypes, width: 118);
        Combo(cacheV, cacheTypes, width: 118);
        ConfigureCacheSlider(cacheKSlider, "K cache precision");
        ConfigureCacheSlider(cacheVSlider, "V cache precision");
        SliderRow(memoryColumn, "K cache", cacheKSlider, cacheK, "The slider and dropdown edit the same K-cache setting. Choosing an ordinary cache type turns TurboQuant off so your selected K/V values become effective. Lower precision reduces KV memory; supported combinations depend on the model and backend.");
        SliderRow(memoryColumn, "V cache", cacheVSlider, cacheV, "The slider and dropdown edit the same V-cache setting. Choosing an ordinary cache type turns TurboQuant off so your selected K/V values become effective. Imported types are preserved when opening this page. Restart a running server to apply changes.");
        BuildTurboQuantPanel();
        Add(memoryColumn, turboPanel);
        Combo(memorySafety, MemoryPolicies.Names, width: 116);
        memorySafety.AccessibleName = "Memory safety";
        var memorySafetyField = Flow(memorySafety, Info(MemoryPolicies.Balanced.Help + " " + MemoryPolicies.Off.Help));
        BuildCustomMemoryPanel();
        Add(performanceColumn, Section("Everyday performance"));
        context.Width = 112;
        Combo(effort, new[] { "low", "medium", "high", "xhigh", "max" }, width: 106);
        PairRow(performanceColumn, Field(thinking), Field("Effort", effort));
        Combo(gpu, new[] { "ALL", "64", "48", "32", "16", "0" }, true, 82);
        PairRow(performanceColumn, Field("CPU", Num(threads, 1, 1024)), Field("GPU", gpu));
        PairRow(performanceColumn, Field("Batch", Num(batch, 1, 65536)), Field("UBatch", Num(ubatch, 1, 65536)));
        Row(performanceColumn, "llama.cpp slots", Num(llamaParallel, 1, 128), "Maximum simultaneous requests for llama.cpp. Its context is shared across slots: increasing this number reduces context per request unless total context is increased. More slots can require more memory. Save and restart to apply.");
        Row(performanceColumn, "PolyStrata / Basalt slots", Num(polyParallel, 1, 8), "Maximum simultaneous requests for PolyStrata or Basalt. Each slot uses memory; extra requests wait. Save and restart to apply.");
        Add(performanceColumn, Flow(ramKv, Info("For llama.cpp only: keep the context (KV) cache in system RAM instead of GPU memory. This frees VRAM but uses more RAM and can slow inference, especially with long contexts. Memory estimates may not reflect this placement. Save and restart to apply.")));
        Add(performanceColumn, Field(flash));
        Add(performanceColumn, Flow(placement, Info("GPU offload and CPU placement share one setting. CPU placement is derived when the model layout is known; hybrid or incomplete metadata remains approximate or Unknown.")));
        Row(performanceColumn, "Memory safety", memorySafetyField);
        Add(performanceColumn, customMemoryPanel);
        Add(page, contextHint);
        Add(page, memory);
        var advancedLink = new LinkLabel { Text = "Acceleration settings", AutoSize = true, Margin = new Padding(5, 7, 7, 3), TabStop = true };
        advancedLink.LinkClicked += (_, _) => tabs.SelectedIndex = 1;
        Add(page, Flow(
            Button("Auto Optimize", async () => { if (Selected != null && info != null) { if (runtime.Active || runtime.ExistingServer) throw new InvalidOperationException("Stop the running server before Auto Optimize so its VRAM is not counted as unavailable."); CaptureProfile(); hardware = await Task.Run(Hardware.Detect); UpdateHardwareText(); bool repaired = engine.EnsureCompatibleProfile(Selected, info); MemoryEstimator.Optimize(Selected, info, hardware, backend); LoadProfile(); unsaved = true; notice.Text = (info.HasPle || info.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase)) && !info.UsesValidatedFlashNextPreset ? "This learned-table architecture has no validated optimization preset. Settings were retained; test a small context on a compatible runtime first." : repaired ? "Optimized values are ready. Flash-Next runtime and its verified local MTP head were repaired where needed; Save or Start to apply." : "Optimized values are ready to review; Save or Start to apply them."; UpdateStatus(); } }),
            Button("Restore imported preset", () => { if (Selected?.KnownGood != null) { foreach (var kv in Selected.KnownGood) Selected.Options[kv.Key] = kv.Value?.DeepClone(); Selected.Acceleration = Selected.Options.B("MtpEnabled") ? "On" : "Off"; LoadProfile(); unsaved = true; notice.Text = "Imported preset restored in the editor; Save or Start to apply it."; UpdateStatus(); } }),
            accelerationSummary,
            advancedLink));
        compatibilityToggle = Button("Show compatibility details", () => { compatibilityPanel.Visible = !compatibilityPanel.Visible; compatibilityToggle.Text = compatibilityPanel.Visible ? "Hide compatibility details" : "Show compatibility details"; });
        Add(page, Flow(Section("Compatibility"), compatibilitySummary, compatibilityToggle));
        compatibilityPanel.Controls.Add(compatibility);
        compatibilityPanel.Visible = false;
        Add(page, compatibilityPanel);
        page.AllowDrop = true;
        page.DragEnter += (_, e) => { if (e.Data?.GetDataPresent(DataFormats.FileDrop) == true) e.Effect = DragDropEffects.Copy; };
        page.DragDrop += async (_, e) => { if (e.Data?.GetData(DataFormats.FileDrop) is string[] paths) await Run(async () => { foreach (var path in paths.Where(x => x.EndsWith(".gguf", StringComparison.OrdinalIgnoreCase))) await AddModel(path); }); };
    }
    void BuildNetwork()
    {
        var page = Page("Network");
        Add(page, Section("Local API & LAN"));
        Add(page, lan);
        Row(page, "Server port", Num(port, 1024, 65535));
        Row(page, "API key", key);
        Add(page, network);
        Add(page, Flow(Button("Copy local URL", () => { RequireLiveConnection(); Clipboard.SetText($"http://127.0.0.1:{store.Value.Port}/v1"); }), Button("Copy LAN URL", () => { RequireLiveConnection(); if (!store.Value.Lan) throw new InvalidOperationException("LAN access is disabled on the running server."); Clipboard.SetText($"http://{Integration.LanAddress()}:{store.Value.Port}/v1"); }), Button("Copy API key", () => { RequireLiveConnection(); Clipboard.SetText(store.Value.ApiKey); }), Button("Copy model ID", () => { RequireLiveConnection(); Clipboard.SetText(runtime.LiveModelId); })));
        Add(page, Flow(Button("Regenerate key", () => { if (runtime.Active) throw new InvalidOperationException("Stop the server before changing its API key."); store.Value.ApiKey = Settings.NewKey(); key.Text = store.Value.ApiKey; store.Save(); notice.Text = "New key saved. Update API clients; imported Qwen integration can be synchronized below."; }), Button("Apply / repair LAN firewall", async () => { Save(); if (!store.Value.Lan) throw new InvalidOperationException("Enable LAN before applying a firewall rule."); await Integration.Firewall(engine.Executable(backend, Selected), store.Value.Port); notice.Text = "LocalSubnet-only firewall rule applied."; })));
        Add(page, Label("LAN binds 0.0.0.0 when enabled. Apply / repair requests administrator access only to create the Windows Firewall rule. Local Qwen Code continues using 127.0.0.1. Restart the server to apply network changes."));
        Add(page, Section("Model API on Tailscale"));
        Add(page, Info("Share the model API privately with your Tailscale devices. Works with PolyStrata and llama.cpp; the existing server API key is required. Sharing stays on while the launcher is closed."));
        Add(page, Flow(Button("Share / repair model API", async () => await Run(async () =>
        {
            RequireLiveConnection();
            await ModelTailnet.Share(store.Value);
            store.Value.ModelTailscale = true;
            store.Save();
            var address = await Ollama.TailnetAddress();
            notice.Text = $"Model API shared: http://{address.Ip}:{store.Value.Port}/v1 (use the server API key).";
        })), Button("Stop sharing model API", async () => await Run(async () =>
        {
            await ModelTailnet.Stop(store.Value.ModelTailscalePort > 0 ? store.Value.ModelTailscalePort : store.Value.Port);
            store.Value.ModelTailscale = false;
            store.Save();
            notice.Text = "Model API sharing stopped.";
        }))));
        Add(page, Section("Ollama API"));
        Add(page, ollama);
        Add(page, ollamaTailnet);
        Add(page, ollamaRequireKey);
        Row(page, "Ollama API key", ollamaKey);
        Add(page, ollamaDebug);
        Add(page, ollamaStatus);
        Add(page, Flow(Button("Copy Ollama URL", () => Clipboard.SetText(Ollama.LocalUrl)), Button("Copy Tailscale URL", async () =>
        {
            if (!store.Value.OllamaEnabled || !store.Value.OllamaTailscale)
                throw new InvalidOperationException("Turn on the Ollama API and Tailscale sharing first.");
            tailnet ??= await Ollama.TailnetAddress();
            if (tailnet.Problem != null)
                throw new InvalidOperationException(tailnet.Problem);
            Clipboard.SetText(tailnet.Url);
        }), Button("Open Ollama log", () => { string log = Ollama.LogFile(store.Root); if (!File.Exists(log)) throw new FileNotFoundException("The Ollama API has not written a log yet."); Process.Start(new ProcessStartInfo(log) { UseShellExecute = true }); })));
        Add(page, Flow(Button("Copy Ollama key", () => { if (!store.Value.OllamaRequireKey) throw new InvalidOperationException("Turn on \"Require an API key\" first."); Clipboard.SetText(store.Value.OllamaApiKey); }), Button("New Ollama key", () =>
        {
            if (!store.Value.OllamaRequireKey)
                throw new InvalidOperationException("Turn on \"Require an API key\" first.");
            store.Value.OllamaApiKey = ollamaKey.Text = Ollama.NewKey();
            store.Save();
            notice.Text = "New Ollama API key saved and in effect now. Update the apps that use it.";
        })));
        Add(page, Label($"For apps that only accept Ollama. It has its own port, {Ollama.Port}, and answers with the loaded model through the server above, whose port, API and key stay as they are. It follows model, port and key changes by itself and keeps running while this window is closed. Tailscale sharing makes it reachable from your tailnet devices only, through Tailscale (no firewall change). Like Ollama it asks for no API key unless you require one; apps send it as \"Authorization: Bearer <key>\", or in a URL as http://ollama:<key>@host:{Ollama.Port}. Key changes apply at once, without a restart."));
        ollamaRequireKey.CheckedChanged += (_, _) =>
        {
            if (ollamaSyncing)
                return;
            if (ollamaRequireKey.Checked && store.Value.OllamaApiKey.Length == 0)
                store.Value.OllamaApiKey = Ollama.NewKey();
            store.Value.OllamaRequireKey = ollamaRequireKey.Checked;
            store.Save();
            ShowOllamaChoice(store.Value.OllamaEnabled, store.Value.OllamaTailscale);
            notice.Text = ollamaRequireKey.Checked ? "The Ollama API now requires its key. Copy it into the apps that use it." : "The Ollama API no longer requires a key.";
            _ = RefreshOllama();
        };
        ollamaDebug.CheckedChanged += (_, _) =>
        {
            if (ollamaSyncing)
                return;
            store.Value.OllamaDebugLog = ollamaDebug.Checked;
            store.Save();
            notice.Text = ollamaDebug.Checked ? "Ollama debug log on: one line of request details per request (never chat text). Turn it off when done." : "Ollama debug log off: only start, stop and errors are logged.";
            _ = RefreshOllama();
        };
        ollama.CheckedChanged += async (_, _) => await SetOllama(ollama.Checked, store.Value.OllamaTailscale);
        ollamaQuick.CheckedChanged += async (_, _) => await SetOllama(ollamaQuick.Checked, store.Value.OllamaTailscale);
        ollamaTailnet.CheckedChanged += async (_, _) => await SetOllama(store.Value.OllamaEnabled || ollamaTailnet.Checked, ollamaTailnet.Checked);
        ollamaTimer.Tick += async (_, _) => await RefreshOllama();
        Add(page, Section("Existing Qwen Code integration"));
        Add(page, Flow(Button("Sync Qwen Code settings", async () =>
        {
            if (Selected == null)
                return;
            RequireLiveConnection();
            await Integration.SyncQwen(store, Selected, engine.Executable(backend, Selected), runtime.LiveModelId, runtime.LiveContext);
            notice.Text = "Qwen Code synchronization completed using the live model ID and context.";
        }), Button("Open Qwen Code", () => { if (!File.Exists(store.Value.LegacyDesktop)) throw new FileNotFoundException("No imported Qwen Code installation was found."); Process.Start(new ProcessStartInfo(store.Value.LegacyDesktop) { UseShellExecute = true }); })));
        Add(page, Label("Import leaves Qwen Code files untouched. Sync invokes the original launcher's integration and compatibility repairs for the selected imported profile."));
    }
    void RequireLiveConnection()
    {
        if (Selected == null || unsaved || restartRequired || !(runtime.Active || runtime.ExistingServer)
            || runtime.LiveProfile != Selected || runtime.LiveModelId.Length == 0 || runtime.LiveContext is null)
            throw new InvalidOperationException("Start or reconnect the selected server with these settings and verify its live model ID and context before copying or synchronizing Qwen Code connection details.");
    }
    void BuildAdvanced()
    {
        var page = Page("Advanced");
        Add(page, Section("Speculative acceleration"));
        Combo(acceleration, new[] { "Auto", "Off", "On", "Force MTP (Experimental)" }, width: 240);
        Row(page, "MTP", acceleration, "MTP uses a learned multi-token prediction head. Auto enables it only when compatible embedded tensors or a selected draft-head file are confirmed. On requires support. Force is an explicit unsupported experiment. MTP is independent of N-gram and both can be active together.");
        var mtpStack = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1 };
        Row(mtpStack, "MTP draft tokens", Num(draft, 1, 16));
        draftPMin.DecimalPlaces = 2;
        draftPMin.Increment = 0.05m;
        draftPMin.Minimum = 0;
        draftPMin.Maximum = 1;
        draftPMin.Width = 82;
        Row(mtpStack, "MTP confidence", draftPMin, "The draft head stops proposing tokens below this confidence. 0.75 is the quality-first value recommended for this head; lowering it may draft more tokens but can reduce acceptance or speed.");
        Add(mtpStack, Flow(draftSampling, Info("Verifies drafted tokens by rejection sampling instead of an exact match. Output follows the same distribution as without MTP, and more drafted tokens are accepted at temperatures above 0. Requires an engine that offers --spec-draft-sampling (the bundled engine from build 12017; not the TurboQuant / Flash-Next runtime). Measured on the 27B NVFP4 with 3 draft tokens and confidence 0: 147 tok/s against 142 without it.")));
        Row(mtpStack, "Draft-head file", draftModel, "Select a small GGUF MTP head made for this exact base model, or a DFlash 2 drafter for it (its GGUF architecture is dflash), which runs as llama.cpp's draft-dflash and drafts a whole block per pass; for DFlash 2, 7 draft tokens and N-gram on are the measured best on the 27B. The launcher's learned PLE metadata is separate from speculative MTP and is not treated as a draft head.");
        Add(mtpStack, Flow(Button("Browse MTP head", () => BrowseFile(draftModel, "GGUF MTP draft head|*.gguf")), Button("Clear MTP head", () => draftModel.Clear())));
        mtpPanel.Controls.Add(mtpStack);
        Add(page, mtpPanel);
        var ngramStack = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 1 };
        Row(ngramStack, "N-gram", Combo(ngram, new[] { "Off", "ngram-simple", "ngram-map-k", "ngram-map-k4v", "ngram-mod", "ngram-cache" }, width: 190), "N-gram speculation predicts from repeated prompt/output patterns without a learned draft model. It is independent of MTP. When both are enabled the launcher emits one combined speculative pipeline and the runtime reports each implementation's activity. This control does not enable or disable a model's learned PLE embedding table; that table is part of the model architecture.");
        ngramPanel.Controls.Add(ngramStack);
        Add(page, ngramPanel);
        Add(page, Section("Sampling"));
        temperature.DecimalPlaces = 2;
        temperature.Increment = 0.05m;
        temperature.Minimum = 0;
        temperature.Maximum = 2;
        temperature.Width = 100;
        temperature.AccessibleName = "Temperature";
        Row(page, "Temperature", temperature, "Controls response variety. Lower values are more predictable; higher values are more varied. Saved per model and sent to Qwen Code. Qwen defaults use 0.70 with thinking off and 1.00 with thinking on; you can edit either value.");
        Add(page, Flow(Button("Use Qwen temperature", () => { temperature.Value = thinking.Checked ? 1.00m : 0.70m; Changed(); })));
        Add(page, Section("PolyStrata engine"));
        Add(page, Flow(showPoly, Info("PolyStrata (github.com/VecSzn/PolyStrata) is an alternative engine for the large MoE models it implements, such as Qwen3.8-Flash-Next. When enabled it appears under Model runtime for those models only; dense models such as Qwen3.8-27B and NVFP4 files keep using llama.cpp. It serves the same API on the same port, bound to this PC only. Install it and run its setup for the model first; the launcher starts, checks and stops its server.")));
        Row(page, "PolyStrata folder", polyRoot);
        Add(page, Flow(polyVersion,
            Button("Check PolyStrata update", async () => await Run(async () =>
            {
                string installed = await PolyStrata.InstalledVersion(store.Value.PolyStrataRoot), latest = await PolyStrata.LatestRelease();
                polyVersion.Text = $"PolyStrata version: {installed} · latest release {latest}";
                notice.Text = installed == latest ? "PolyStrata is up to date." : $"PolyStrata {latest} is available. Stop the server, then choose Update PolyStrata.";
            })),
            Button("Update PolyStrata", async () => await Run(async () =>
            {
                if (runtime.Active || runtime.ExistingServer)
                    throw new InvalidOperationException("Stop the server before updating PolyStrata.");
                string latest = await PolyStrata.LatestRelease(), installed = await PolyStrata.InstalledVersion(store.Value.PolyStrataRoot);
                if (installed == latest) { notice.Text = $"PolyStrata {latest} is already installed."; return; }
                if (MessageBox.Show(this, $"Update PolyStrata from {installed} to {latest}? The launcher checks out that release and runs PolyStrata's own updater (engine, Python packages, model settings). Model files are not changed; Roll back returns to {installed}.", "Update PolyStrata", MessageBoxButtons.YesNo, MessageBoxIcon.Information) != DialogResult.Yes)
                    return;
                notice.Text = $"Updating PolyStrata to {latest}… this can take several minutes.";
                await PolyStrata.Update(store.Value.PolyStrataRoot, latest, line => runtime.AppendExternalLog("PolyStrata update", line));
                polyVersion.Text = $"PolyStrata version: {latest}";
                notice.Text = $"PolyStrata updated to {latest}. Start a PolyStrata model to confirm it; Roll back returns to {installed}.";
            })),
            Button("Roll back PolyStrata", async () => await Run(async () =>
            {
                if (runtime.Active || runtime.ExistingServer)
                    throw new InvalidOperationException("Stop the server before rolling back PolyStrata.");
                string previous = await PolyStrata.Rollback(store.Value.PolyStrataRoot, line => runtime.AppendExternalLog("PolyStrata rollback", line));
                polyVersion.Text = $"PolyStrata version: {previous}";
                notice.Text = $"PolyStrata rolled back to {previous}.";
            }))));
        Add(page, Flow(Button("Choose PolyStrata folder", () => { using var d = new FolderBrowserDialog { InitialDirectory = Directory.Exists(polyRoot.Text) ? polyRoot.Text : @"C:\" }; if (d.ShowDialog(this) == DialogResult.OK) { polyRoot.Text = d.SelectedPath; store.Value.PolyStrataRoot = d.SelectedPath; store.Save(); notice.Text = PolyStrata.InstallProblem(d.SelectedPath) ?? $"PolyStrata found with {PolyStrata.Configs(d.SelectedPath).Count()} installed model config(s)."; } })));
        Add(page, Section("Experimental features"));
        Add(page, Flow(showTurbo, Info("Enables the per-model TurboQuant controls on the Model page. TurboQuant uses a pinned experimental native CUDA runtime to compress K/V cache memory. It never modifies model weights. Turning this visibility switch off requires resolving any model that still has TurboQuant enabled.")));
        Add(page, Section("Basalt engine"));
        Add(page, Info("Basalt runs Qwen3.8 Flash-Next on a Blackwell GPU using a separate .basalt model pack. Choose a pack converted from this model with its image projector and MTP drafter."));
        Row(page, "Basalt folder", basaltRoot);
        Add(page, Flow(Button("Choose Basalt folder", () => { using var d = new FolderBrowserDialog { InitialDirectory = Directory.Exists(basaltRoot.Text) ? basaltRoot.Text : @"C:\AI" }; if (d.ShowDialog(this) == DialogResult.OK) { basaltRoot.Text = store.Value.BasaltRoot = d.SelectedPath; store.Save(); } })));
        Row(page, "Basalt model pack", basaltPack);
        Add(page, Flow(Button("Choose Basalt pack", () => { if (Selected == null) throw new InvalidOperationException("Select a model first."); using var d = new OpenFileDialog { Filter = "Basalt model pack|*.basalt", CheckFileExists = true }; if (d.ShowDialog(this) == DialogResult.OK) { basaltPack.Text = Selected.BasaltPack = d.FileName; store.Save(); notice.Text = "Basalt pack saved for this model."; } })));
        Add(page, Section("Engine & hardware"));
        Row(page, "Model runtime", Combo(runtimeChoice, new[] { "Bundled", "TurboQuant / Flash-Next (Experimental)" }, width: 300), "Runtime choice is saved per model. Bundled is the updatable upstream llama.cpp engine. The TurboQuant / Flash-Next runtime adds combined speculative decoding and native TurboQuant support. PolyStrata appears when enabled above, for the MoE models it supports.");
        Add(page, runtimeSummary);
        Row(page, "Backend", Combo(backendChoice, new[] { "Auto", "CUDA", "Vulkan", "CPU" }), "Auto probes available devices. NVIDIA uses CUDA when its driver supports the bundled runtime; other GPUs try Vulkan. CPU is the fallback. GPU drivers are provided by your hardware vendor.");
        Add(page, Flow(cpuMoe, Info("For Flash-Next on a 32 GB GPU, hybrid placement permanently keeps the selected number of early expert layers in RAM and places the remaining expert layers on CUDA. Unlike a dynamic expert cache, permanent offload also reduces RAM traffic while processing large Qwen Code prompts.")));
        Row(page, "CPU MoE layers", Num(cpuMoeLayers, 0, 256), "Flash-Next has 48 layers. The RTX 5090 / 96 GB optimized value is 36: 36 expert layers remain SSD-backed/RAM-resident and 12 stay permanently on the GPU. Lower values use more VRAM; 0 retains the legacy all-CPU placement.");
        Add(page, Flow(moeCache, Info("The dynamic cache can improve short-token generation, but large prompt batches bypass it. Leave it off for the 96 GB Flash-Next profile so VRAM is used for permanent expert-layer offload instead.")));
        Row(page, "RAM working set GiB", Num(workingSetLimit, 0, 1024), "Hard ceiling for this server's resident Windows working set. The Qwen-optimized value is 65 GiB, leaving roughly 12–17 GiB for Windows and other apps while clean GGUF pages are evicted back to their SSD mapping. Zero disables the ceiling.");
        backendChoice.SelectedIndexChanged += async (_, _) => { if (!loading) await Run(async () => { if (runtime.Active) throw new InvalidOperationException("Stop the server before changing backend."); store.Value.Backend = backendChoice.Text; backend = await engine.Resolve(store.Value.Backend, hardware, Selected); UpdateHardwareText(); probe = await engine.Inspect(backend, Selected); store.Save(); RefreshEstimates(); }); };
        runtimeChoice.SelectedIndexChanged += async (_, _) => { if (!loading) await Run(ChangeRuntime); };
        Combo(defaultMemorySafety, MemoryPolicies.Names, width: 142);
        Row(page, "New model safety", defaultMemorySafety);
        tips.SetToolTip(defaultMemorySafety, "This is only the default for models added in the future. It never rewrites existing profiles.");
        Add(page, Secondary("Full adapter details appear here; shared system memory is not counted as dedicated VRAM."));
        var hardwareDetails = Secondary("Detecting adapters…");
        hardwareText.Tag = hardwareDetails;
        Add(page, hardwareDetails);
        Add(page, Section("Specialist overrides"));
        Row(page, "Vision projector", projector);
        Add(page, Flow(Button("Browse projector", () => BrowseFile(projector, "GGUF|*.gguf")), Button("Clear projector", () => projector.Clear())));
        Row(page, "Chat template file", template);
        Add(page, Flow(Button("Browse template", () => BrowseFile(template, "Jinja template|*.jinja;*.jinja2|All files|*.*")), Button("Use embedded template", () => template.Clear())));
        Row(page, "Custom arguments", custom, "Advanced: numeric --seed, --temp, --top-p, --top-k, --min-p, --repeat-penalty, --presence-penalty and --frequency-penalty are accepted. Managed flags and duplicates are rejected, including sampling already managed by imported Qwen profiles.");
        Add(page, Section("Profiles & files"));
        Row(page, "Default models folder", modelFolder);
        Add(page, Flow(Button("Choose folder", () => { using var d = new FolderBrowserDialog { InitialDirectory = store.Value.ModelsDirectory }; if (d.ShowDialog(this) == DialogResult.OK) { modelFolder.Text = d.SelectedPath; Save(); } }), Button("Import Qwen schema 3", async () => { if (runtime.Active) throw new InvalidOperationException("Stop the server before importing profiles."); using var d = new OpenFileDialog { Filter = "Qwen launcher configuration|*.json" }; if (d.ShowDialog(this) == DialogResult.OK) { store.Import(d.FileName); await ReloadModels(); } })));
    }
    void BuildDiagnostics()
    {
        var page = new TabPage("Diagnostics") { Padding = new Padding(10) };
        tabs.TabPages.Add(page);
        var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 3 };
        layout.RowStyles.Add(new(SizeType.AutoSize));
        layout.RowStyles.Add(new(SizeType.AutoSize));
        layout.RowStyles.Add(new(SizeType.Percent, 100));
        page.Controls.Add(layout);
        logs.Font = new Font("Cascadia Mono", 9f);
        layout.Controls.Add(Section("Runtime logs"), 0, 0);
        layout.Controls.Add(Flow(Button("Copy report", () => Clipboard.SetText(Report())), Button("Save report", () => { using var d = new SaveFileDialog { Filter = "Diagnostic report|*.json", FileName = "launcher-diagnostics.json" }; if (d.ShowDialog(this) == DialogResult.OK) File.WriteAllText(d.FileName, Report()); }), Info("Reports exclude runtime output, API keys, paths, model names and conversations. Logs here are local and may include engine metadata. Review before sharing.")), 0, 1);
        layout.Controls.Add(logs, 0, 2);
    }
    void BuildAbout()
    {
        var page = Page("About / Updates");
        Add(page, Section("llama.cpp Launcher"));
        Add(page, version);
        Add(page, autoCheck);
        autoCheck.CheckedChanged += (_, _) => { if (!loading) { store.Value.CheckUpdatesOnOpen = autoCheck.Checked; store.Save(); } };
        installUpdateButton = Button("Download and install update…", InstallOnlineUpdate);
        installUpdateButton.Enabled = false;
        releaseNotesButton = Button("View release notes", () =>
        {
            if (checkedEngineUpdate != null)
                Process.Start(new ProcessStartInfo(checkedEngineUpdate.Release.HtmlUrl) { UseShellExecute = true });
        });
        releaseNotesButton.Enabled = false;
        Add(page, Flow(Button("Check for updates", CheckForUpdates), releaseNotesButton, installUpdateButton,
            Button("Install engine bundle…", async () => { if (runtime.Active || runtime.ExistingServer) throw new InvalidOperationException("Stop the server before staging an engine."); using var d = new FolderBrowserDialog { Description = "Select a trusted engine bundle with manifest.json and cpu/cuda/vulkan subfolders" }; if (d.ShowDialog(this) == DialogResult.OK) { await engine.Stage(d.SelectedPath, backend); probe = await engine.Inspect(backend, Selected); version.Text = VersionText(); updateStatus.Text = "Engine probes passed. Previous engine retained. Start a model to verify inference; use Roll Back engine if it fails."; } }),
            Button("Roll back engine", async () => { if (runtime.Active || runtime.ExistingServer) throw new InvalidOperationException("Stop the server before rollback."); await engine.Rollback(backend); probe = await engine.Inspect(backend, Selected); version.Text = VersionText(); updateStatus.Text = "Previous engine restored."; })));
        Add(page, updateStatus);
        Add(page, Label("The Updates button checks the official llama.cpp Windows x64 builds. Download and installation always require a separate click. The CPU, CUDA and Vulkan files are SHA-256 checked, staged separately, and probed before they become active; the previous engine stays available for rollback. Model files and profile settings are preserved. The experimental TurboQuant / Flash-Next runtime is separate and is not replaced by this update."));
        Add(page, Flow(Button("Third-party licenses", () => { var path = Path.Combine(AppContext.BaseDirectory, "licenses", "THIRD-PARTY-NOTICES.txt"); if (File.Exists(path)) Process.Start(new ProcessStartInfo(path) { UseShellExecute = true }); }), Button("Create desktop shortcut", () => { Integration.DesktopShortcut(); notice.Text = "Desktop shortcut created."; }), Button("Open settings folder", () => Process.Start(new ProcessStartInfo(store.Root) { UseShellExecute = true }))));
        tabs.SelectedIndexChanged += async (_, _) => { if (tabs.SelectedIndex == 4 && store.Value.CheckUpdatesOnOpen && !suppressAutoUpdateCheck) await CheckForUpdates(); };
    }
    async Task OpenUpdates()
    {
        suppressAutoUpdateCheck = true;
        try { tabs.SelectedIndex = 4; }
        finally { suppressAutoUpdateCheck = false; }
        await CheckForUpdates();
    }
    async Task CheckForUpdates()
    {
        if (updateCheckRunning) return;
        updateCheckRunning = true;
        installUpdateButton.Enabled = false;
        releaseNotesButton.Enabled = false;
        updateStatus.Text = "Checking official llama.cpp Windows x64 builds…";
        try
        {
            checkedEngineUpdate = await engine.CheckUpdates(backend);
            var check = checkedEngineUpdate;
            releaseNotesButton.Enabled = true;
            if (!EngineManager.TryBuildNumber(check.InstalledVersion, out int installedBuild))
            {
                updateStatus.Text = $"Found upstream build {check.Release.Tag}, but could not identify the installed bundled build. No changes were made.";
                return;
            }
            if (!check.UpdateAvailable)
            {
                updateStatus.Text = installedBuild >= (EngineManager.TryBuildNumber(check.Release.Tag, out int latestBuild) ? latestBuild : 0)
                    ? $"Bundled engine b{installedBuild} is current. Latest complete official Windows x64 build: {check.Release.Tag}."
                    : $"Installed bundled engine: b{installedBuild}. Latest complete official Windows x64 build: {check.Release.Tag}.";
                return;
            }
            long mib = (check.Release.DownloadBytes + 1024 * 1024 - 1) / (1024 * 1024);
            bool serverStopped = !runtime.Active && !runtime.ExistingServer;
            updateStatus.Text = $"Official upstream build {check.Release.Tag} is available (bundled engine b{installedBuild}). The Windows x64 CPU, CUDA 13, CUDA runtime libraries, and Vulkan files total about {mib:N0} MiB. "
                + (serverStopped ? "Choose Download and install update to stage it." : "Stop the live server before installing.");
            installUpdateButton.Enabled = serverStopped;
        }
        catch (Exception ex)
        {
            checkedEngineUpdate = null;
            updateStatus.Text = "Update check failed: " + runtime.Redact(ex.Message);
        }
        finally { updateCheckRunning = false; }
    }
    async Task InstallOnlineUpdate()
    {
        if (runtime.Active || runtime.ExistingServer)
            throw new InvalidOperationException("Stop the live server before installing an engine update.");
        var check = checkedEngineUpdate ?? throw new InvalidOperationException("Check for updates before installing.");
        if (!check.UpdateAvailable)
            throw new InvalidOperationException("There is no newer checked engine build to install.");
        long mib = (check.Release.DownloadBytes + 1024 * 1024 - 1) / (1024 * 1024);
        string selectedNote = Selected?.RuntimeId == EngineManager.FlashNextRuntime
            ? "\nYour selected model uses the separate experimental TurboQuant / Flash-Next runtime, which this update will leave unchanged."
            : "";
        var answer = MessageBox.Show(this,
            $"Download and stage official llama.cpp build {check.Release.Tag}?\n\nAbout {mib:N0} MiB will be downloaded for the Windows x64 CPU, CUDA 13, CUDA runtime, and Vulkan engines. Downloads are SHA-256 checked. The current engine and your model settings remain available if you roll back; starting a model is still required to confirm inference.{selectedNote}",
            "Install llama.cpp engine update", MessageBoxButtons.YesNo, MessageBoxIcon.Information);
        if (answer != DialogResult.Yes) return;
        installUpdateButton.Enabled = false;
        updateStatus.Text = "Starting verified engine download…";
        var progress = new Progress<EngineUpdateProgress>(p =>
        {
            if (p.Stage == "Downloading")
                updateStatus.Text = $"Downloading {p.AssetName}: {p.AssetDownloaded / 1024d / 1024d:0}/{p.AssetSize / 1024d / 1024d:0} MiB · total {p.TotalDownloaded / 1024d / 1024d:0}/{p.TotalSize / 1024d / 1024d:0} MiB.";
            else
                updateStatus.Text = p.Stage + "…";
        });
        try
        {
            await engine.InstallUpdate(check, backend, progress);
            checkedEngineUpdate = null;
            if (Selected?.RuntimeId != EngineManager.FlashNextRuntime)
                probe = await engine.Inspect(backend, Selected);
            version.Text = VersionText();
            RefreshEstimates();
            updateStatus.Text = $"Build {check.Release.Tag} is staged as the bundled engine. Start your model to confirm inference; Roll Back engine restores the previous build." + selectedNote;
        }
        catch (Exception ex)
        {
            updateStatus.Text = "The update was not installed: " + runtime.Redact(ex.Message);
            throw;
        }
        finally
        {
            installUpdateButton.Enabled = checkedEngineUpdate?.UpdateAvailable == true && !runtime.Active && !runtime.ExistingServer;
        }
    }
    void UpdateHardwareText()
    {
        Gpu? activeGpu = backend == "CUDA"
            ? hardware.Gpus.FirstOrDefault(g => g.Vendor == "NVIDIA")
            : backend == "Vulkan" ? hardware.Gpus.FirstOrDefault() : null;
        hardwareText.Text = activeGpu == null
            ? $"{backend} · {hardware.Cpu} · {hardware.PhysicalCores}C/{hardware.LogicalCores}T · {hardware.RamGiB:0} GB RAM ({hardware.AvailableRamGiB:0} available)"
            : $"{backend} · {activeGpu.Name} · {activeGpu.TotalGiB:0.#} GB dedicated VRAM ({activeGpu.AvailableGiB:0.#} available{(activeGpu.Estimated ? ", estimated" : "")}) · {hardware.PhysicalCores}C/{hardware.LogicalCores}T · {hardware.RamGiB:0} GB RAM ({hardware.AvailableRamGiB:0} available)";
        if (hardwareText.Tag is Label details)
            details.Text = string.Join("\n", hardware.Gpus.Select(g => $"{g.Name} · {g.Vendor} · {g.TotalGiB:0.#} GB dedicated VRAM{(g.Estimated ? " (availability estimated)" : $" · {g.AvailableGiB:0.#} GB available")}")) +
                $"\n{hardware.Cpu} · {hardware.PhysicalCores} physical cores / {hardware.LogicalCores} logical processors\nSystem RAM · {hardware.RamGiB:0.#} GB installed · {hardware.AvailableRamGiB:0.#} GB currently available";
    }
    string VersionText() => "Application  1.2.1\nllama.cpp  " + (probe?.Version.Trim() ?? "Unavailable") + "\nBackend  " + backend + "\nRuntime  " + (Selected?.RuntimeId ?? "Bundled");
    string Report() => runtime.Report(hardware, info, Selected, backend, probe?.Version ?? "Unknown");
    async Task Initialize()
    {
        await Run(async () => { hardware = await Task.Run(Hardware.Detect); backend = await engine.Resolve(store.Value.Backend, hardware); UpdateHardwareText(); probe = await engine.Inspect(backend); version.Text = VersionText(); await ReloadModels(); if (!runtime.ExistingServer && string.IsNullOrWhiteSpace(notice.Text)) notice.Text = store.Notice; if (!store.Value.WelcomeDone) { using var welcome = new Form { Text = "Welcome to llama.cpp Launcher", Font = Font, Size = new Size(610, 390), StartPosition = FormStartPosition.CenterParent, AutoScaleMode = AutoScaleMode.Dpi }; var stack = new TableLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, Padding = new Padding(24), ColumnCount = 1 }; welcome.Controls.Add(stack); Add(stack, Label("Your local model workspace", 18)); Add(stack, Label(hardware.Summary + "\nBackend: " + backend)); Add(stack, Button("Choose model folder", () => { using var f = new FolderBrowserDialog(); if (f.ShowDialog(welcome) == DialogResult.OK) store.Value.ModelsDirectory = f.SelectedPath; })); Add(stack, Button("Ready — add a model", () => welcome.Close())); welcome.ShowDialog(this); store.Value.WelcomeDone = true; store.Save(); modelFolder.Text = store.Value.ModelsDirectory; } var recovery = store.Value.StartupRecovery; if (!runtime.ExistingServer && !runtime.Active && Selected != null && store.Value.StartupFailed && recovery?.ProfileId == Selected.Id) { string cause = string.IsNullOrWhiteSpace(recovery.FirstActionableCause) ? "No actionable stderr line was captured." : recovery.FirstActionableCause; notice.Text = "Previous startup failed for this model. Safe settings keep its runtime and GPU backend while leaving the saved profile intact."; var choice = MessageBox.Show(this, $"Previous startup failed for this model.\n\nFirst cause: {cause}\nRuntime: {recovery.RuntimeId}\nBackend: {recovery.Backend}\n\nYes: retry with temporary safe settings\nNo: keep settings and retry using Start\nCancel: stay stopped", "Startup recovery", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Warning); if (choice == DialogResult.Yes) await Start(true); } });
        loading = false;
        UpdateStatus();
        ShowOllamaChoice(store.Value.OllamaEnabled, store.Value.OllamaTailscale);
        if (store.Value.ModelTailscale)
            await Run(async () => { await ModelTailnet.Share(store.Value); store.Save(); });
        if (store.Value.OllamaEnabled)
            try { await Ollama.Apply(store.Value, store.Root, true, store.Value.OllamaTailscale); } // also repairs the sign-in entry after an update
            catch (Exception ex) { notice.Text = "Ollama API: " + ex.Message; }
        await RefreshOllama();
        ollamaTimer.Start();
        await CleanVisionCache();                       // also what a crashed or killed server left
    }
    // PolyStrata's encoded pictures of servers that have ended (PolyStrata.CleanVisionCache), at Stop and on opening.
    // A stopped server's processes take a moment to end, and its directory is kept until they have: after a Stop
    // this tries again for up to 10 seconds.
    async Task CleanVisionCache(bool afterStop = false)
    {
        try
        {
            string root = store.Value.PolyStrataRoot;
            for (int i = 0; i < (afterStop ? 20 : 1); i++)
            {
                if (await Task.Run(() => PolyStrata.CleanVisionCache(root)) == 0)
                    return;
                await Task.Delay(500);
            }
        }
        catch (Exception) { } // best effort: it never holds up Stop
    }
    // The Ollama API switches: running and starting at sign-in while on, shared on the tailnet while both are on.
    async Task SetOllama(bool on, bool share)
    {
        if (ollamaSyncing)
            return;
        ShowOllamaChoice(on, share);
        ollama.Enabled = ollamaQuick.Enabled = ollamaTailnet.Enabled = false;
        ollamaStatus.Text = on ? "Ollama API: starting…" : "Ollama API: stopping…";
        try
        {
            await Ollama.Apply(store.Value, store.Root, on, share);
            store.Value.OllamaEnabled = on;
            store.Value.OllamaTailscale = share;
            store.Save();
            tailnet = null;
        }
        catch (Exception ex)
        {
            ShowOllamaChoice(store.Value.OllamaEnabled, store.Value.OllamaTailscale);
            ShowError(ex);
        }
        finally { ollama.Enabled = ollamaQuick.Enabled = ollamaTailnet.Enabled = true; }
        await RefreshOllama();
    }
    void ShowOllamaChoice(bool on, bool share)
    {
        ollamaSyncing = true;
        ollama.Checked = ollamaQuick.Checked = on;
        ollamaTailnet.Checked = share;
        ollamaRequireKey.Checked = store.Value.OllamaRequireKey;
        ollamaDebug.Checked = store.Value.OllamaDebugLog;
        ollamaKey.Text = store.Value.OllamaRequireKey ? store.Value.OllamaApiKey : "";
        ollamaSyncing = false;
    }
    async Task RefreshOllama()
    {
        if (ollamaRefreshing || closing)
            return;
        ollamaRefreshing = true;
        try
        {
            var s = store.Value;
            var state = await Ollama.Probe();
            if (s.OllamaEnabled && state == Ollama.Status.Off && DateTime.UtcNow - ollamaRestarted > TimeSpan.FromSeconds(30))
            {
                ollamaRestarted = DateTime.UtcNow;     // on, but it was stopped or ended: start it again
                try { state = await Ollama.Start(s, store.Root); } catch (Exception) { }
            }
            if (s.OllamaEnabled && s.OllamaTailscale && tailnet == null)
                tailnet = await Ollama.TailnetAddress();
            string model = runtime.Active || runtime.ExistingServer ? $"the server on port {s.Port}" : $"port {s.Port} (start a model to use it)";
            ollamaStatus.Text = state switch
            {
                Ollama.Status.PortTaken => $"Ollama API: port {Ollama.Port} is used by another program (Ollama itself?). Quit it to use this one.",
                Ollama.Status.Running when !s.OllamaEnabled => $"Ollama API: running, started outside this launcher. Turn it on here to manage it.",
                Ollama.Status.Running => $"Ollama API: on at {Ollama.LocalUrl}, answering through {model}" + (s.OllamaRequireKey ? ", API key required" : "") + (s.OllamaDebugLog ? ", DEBUG LOG ON" : "")
                    + (!s.OllamaTailscale ? "" : tailnet?.Problem is string problem ? "\nTailscale: " + problem : $"\nTailscale: {tailnet!.Url}" + (tailnet.Name.Length > 0 ? $" or http://{tailnet.Name}:{Ollama.Port}" : "")),
                _ => s.OllamaEnabled ? "Ollama API: on, but not answering. Open the Ollama log to see why." : "Ollama API: off",
            };
        }
        catch (Exception ex) { ollamaStatus.Text = "Ollama API: " + ex.Message; }
        finally { ollamaRefreshing = false; }
    }
    async Task ReloadModels()
    {
        var pruned = store.PruneMissingModels(runtime?.LiveProfile?.Id);
        loading = true;
        models.Items.Clear();
        foreach (var p in store.Value.Models)
            models.Items.Add(p);
        models.SelectedItem = store.Value.Models.FirstOrDefault(p => p.Id == store.Value.ActiveId) ?? store.Value.Models.FirstOrDefault();
        theme.SelectedItem = store.Value.Theme;
        backendChoice.SelectedItem = store.Value.Backend;
        showTurbo.Checked = store.Value.ShowTurboQuantControls;
        showPoly.Checked = store.Value.PolyStrataEnabled;
        polyRoot.Text = store.Value.PolyStrataRoot;
        basaltRoot.Text = store.Value.BasaltRoot;
        SyncRuntimeChoices();
        defaultMemorySafety.SelectedItem = store.Value.DefaultMemorySafety;
        port.Value = store.Value.Port;
        lan.Checked = store.Value.Lan;
        key.Text = store.Value.ApiKey;
        modelFolder.Text = store.Value.ModelsDirectory;
        autoCheck.Checked = store.Value.CheckUpdatesOnOpen;
        loading = false;
        await SelectModel();
        if (pruned.Count > 0)
            notice.Text = $"Removed {pruned.Count} model(s) whose GGUF file no longer exists: {string.Join(", ", pruned.Select(p => p.Name))}. "
                + "Their settings are kept in removed-models.json; adding the same file again starts a fresh profile.";
    }
    async Task SelectModel()
    {
        if (Selected == null)
        {
            info = null;
            modelTitle.Text = "Add a GGUF to begin";
            return;
        }
        store.Value.ActiveId = Selected.Id;
        info = null;
        LoadProfile();
        try
        {
            var p = Selected;
            var parsed = await Task.Run(() => GgufInspector.Inspect(p.Path));
            if (Selected != p)
                return;
            info = parsed;
            bool repaired = engine.EnsureCompatibleProfile(p, parsed);
            backend = await engine.Resolve(store.Value.Backend, hardware, p);
            probe = await engine.Inspect(backend, p);
            UpdateHardwareText();
            version.Text = VersionText();
            LoadProfile();
            store.Save();
            if (repaired)
                notice.Text = "Flash-Next profile repaired: compatible CUDA runtime selected and the verified local MTP head attached when available.";
            if (await runtime.ReconcileExisting(store.Value.Models))
            {
                if (runtime.LiveProfile is Profile live && live != Selected)
                {
                    models.SelectedItem = live;
                    return;
                }
                notice.Text = runtime.Active && runtime.State.Contains("Live", StringComparison.Ordinal)
                    ? "Live server reconnected. The model stayed loaded while the launcher was closed."
                    : runtime.Error;
            }
            RefreshEstimates();
            UpdateStatus();
        }
        catch (Exception ex) { modelTitle.Text = Selected.Name; modelDetails.Text = "Model unavailable: " + runtime.Redact(ex.Message); compatibility.Text = "! Select an accessible, valid GGUF model."; }
    }
    void LoadProfile()
    {
        if (Selected == null)
            return;
        loading = true;
        var p = Selected;
        var o = p.Options;
        context.Maximum = info?.NativeContext > 0 ? Math.Min(1048576, Math.Max(info.NativeContext, o.I("ContextSize"))) : 1048576;
        context.Value = Math.Clamp(o.I("ContextSize", 4096), 256, context.Maximum);
        llamaParallel.Value = Math.Clamp(o.I("ParallelSlots", 1), 1, 128);
        polyParallel.Value = Math.Clamp(o.I("PolyParallelSlots", PolyStrata.ReadParallel(p.PolyStrataConfig)), 1, 8);
        EnsureComboValue(cacheK, o.S("CacheK"));
        EnsureComboValue(cacheV, o.S("CacheV"));
        gpu.Text = o.S("GpuLayers");
        threads.Value = Math.Clamp(o.I("Threads", 8), 1, 1024);
        batch.Value = Math.Clamp(o.I("BatchSize", 512), 1, 65536);
        ubatch.Value = Math.Clamp(o.I("UBatchSize", 128), 1, 65536);
        draft.Value = Math.Clamp(o.I("MtpDraftMax", 3), 1, 16);
        draftPMin.Value = Math.Clamp((decimal)o.D("MtpDraftPMin", 0.75), draftPMin.Minimum, draftPMin.Maximum);
        draftSampling.Checked = o.S("MtpDraftSampling") == "probabilistic";
        thinking.Checked = o.B("Thinking");
        temperature.Value = Math.Clamp((decimal)o.D("Temperature", 0.7), 0, 2);
        flash.Checked = o.B("FlashAttention");
        ramKv.Checked = o.B("ContextCacheInRam");
        cpuMoe.Checked = o.B("CpuMoe");
        cpuMoeLayers.Value = Math.Clamp(o.I("CpuMoeLayers", 36), (int)cpuMoeLayers.Minimum, (int)cpuMoeLayers.Maximum);
        moeCache.Checked = o.B("MoeCacheEnabled");
        workingSetLimit.Value = Math.Clamp(o.I("WorkingSetLimitGiB", 65), (int)workingSetLimit.Minimum, (int)workingSetLimit.Maximum);
        effort.SelectedItem = o.S("ReasoningEffort", "medium");
        acceleration.SelectedItem = p.Acceleration;
        ngram.SelectedItem = p.Ngram;
        draftModel.Text = p.DraftModel;
        basaltPack.Text = p.BasaltPack;
        runtimeChoice.SelectedItem = p.RuntimeId;
        turboEnabled.Checked = p.TurboQuantEnabled;
        turboPreset.SelectedItem = p.TurboQuantPreset;
        turboK.SelectedItem = p.TurboQuantK;
        turboV.SelectedItem = p.TurboQuantV;
        showTurbo.Checked = store.Value.ShowTurboQuantControls;
        MemoryPolicies.Normalize(p);
        memorySafety.SelectedItem = p.MemorySafety;
        customVramReserve.Value = Math.Clamp((decimal)p.CustomVramReserveGiB, customVramReserve.Minimum, customVramReserve.Maximum);
        customRamReserve.Value = Math.Clamp((decimal)p.CustomRamReserveGiB, customRamReserve.Minimum, customRamReserve.Maximum);
        customAction.SelectedItem = p.CustomOverBudgetAction;
        custom.Text = p.CustomArguments;
        projector.Text = o.S("Mmproj");
        template.Text = o.S("ChatTemplate");
        modelTitle.Text = p.Name;
        modelDetails.Text = info?.Summary ?? "Inspecting GGUF header…";
        thinking.Enabled = p.Legacy || info?.Reasoning == true;
        effort.Enabled = thinking.Enabled;
        SyncContextSlider();
        SyncCacheSlider(cacheK, cacheKSlider);
        SyncCacheSlider(cacheV, cacheVSlider);
        customMemoryPanel.Visible = p.MemorySafety == "Custom";
        UpdateConditionalControls();
        loading = false;
        RefreshEstimates();
    }
    void CaptureProfile()
    {
        if (loading)
            return;
        var s = store.Value;
        s.Port = (int)port.Value;
        s.Lan = lan.Checked;
        s.ModelsDirectory = modelFolder.Text;
        if (Selected == null)
            return;
        var p = Selected;
        var o = p.Options;
        if (p.Legacy && o.I("ContextSize") != (int)context.Value)
            o["MaxOutputTokens"] = Math.Min(32768, Math.Max(128, (int)context.Value / 2));
        o["ContextSize"] = (int)context.Value;
        o["ParallelSlots"] = (int)llamaParallel.Value;
        o["PolyParallelSlots"] = (int)polyParallel.Value;
        o["CacheK"] = cacheK.Text;
        o["CacheV"] = cacheV.Text;
        o["GpuLayers"] = gpu.Text;
        o["Threads"] = (int)threads.Value;
        o["ThreadsBatch"] = (int)threads.Value;
        o["BatchSize"] = (int)batch.Value;
        o["UBatchSize"] = (int)ubatch.Value;
        o["MtpDraftMax"] = (int)draft.Value;
        o["MtpDraftPMin"] = (double)draftPMin.Value;
        o["MtpDraftSampling"] = draftSampling.Checked ? "probabilistic" : "greedy";
        p.SetThinking(thinking.Checked);
        o["Temperature"] = (double)temperature.Value;
        o["FlashAttention"] = flash.Checked;
        o["ContextCacheInRam"] = ramKv.Checked;
        o["CpuMoe"] = cpuMoe.Checked;
        o["CpuMoeLayers"] = (int)cpuMoeLayers.Value;
        o["MoeCacheEnabled"] = moeCache.Checked;
        o["WorkingSetLimitGiB"] = (int)workingSetLimit.Value;
        o["ReasoningEffort"] = effort.Text;
        o["Mmproj"] = projector.Text;
        o["ChatTemplate"] = template.Text;
        p.Acceleration = acceleration.Text;
        p.Ngram = ngram.Text;
        p.DraftModel = draftModel.Text;
        p.BasaltPack = basaltPack.Text.Trim();
        s.BasaltRoot = basaltRoot.Text.Trim();
        p.RuntimeId = runtimeChoice.Text;
        p.TurboQuantEnabled = turboEnabled.Checked;
        p.TurboQuantPreset = turboPreset.Text;
        p.TurboQuantK = turboK.Text;
        p.TurboQuantV = turboV.Text;
        p.CustomArguments = custom.Text;
        p.MemorySafety = memorySafety.Text;
        p.CustomVramReserveGiB = (double)customVramReserve.Value;
        p.CustomRamReserveGiB = (double)customRamReserve.Value;
        p.CustomOverBudgetAction = customAction.Text;
    }
    void Save()
    {
        CaptureProfile();
        store.Save();
        unsaved = false;
        restartRequired = runtime.Active;
        notice.Text = runtime.Active ? "Settings saved. The running server still uses the previous values; Restart to apply." : "Settings saved.";
        UpdateStatus();
    }
    void Changed()
    {
        if (loading)
            return;
        CaptureProfile();
        unsaved = true;
        if (runtime.Active)
            restartRequired = true;
        UpdateConditionalControls();
        RefreshEstimates();
    }
    void CacheChanged(ComboBox combo, CompactTrackBar slider)
    {
        if (loading) return;
        bool wasTurbo = turboEnabled.Checked;
        if (wasTurbo)
        {
            loading = true;
            try { turboEnabled.Checked = false; }
            finally { loading = false; }
        }
        SyncCacheSlider(combo, slider);
        Changed();
        if (wasTurbo)
            notice.Text = "TurboQuant turned off; ordinary K/V cache values are selected. " +
                (runtime.Active ? "Save and Restart to apply." : "Save to keep these settings.");
    }
    void MemorySafetyChanged(object? sender, EventArgs e)
    {
        if (loading || Selected == null || string.IsNullOrWhiteSpace(memorySafety.Text))
            return;
        customMemoryPanel.Visible = memorySafety.Text == "Custom";
        Changed();
    }
    void DefaultMemorySafetyChanged(object? sender, EventArgs e)
    {
        if (loading || string.IsNullOrWhiteSpace(defaultMemorySafety.Text))
            return;
        store.Value.DefaultMemorySafety = defaultMemorySafety.Text;
        store.Save();
        notice.Text = "Default updated for newly added models. Existing profiles were not changed.";
    }
    void ShowTurboChanged(object? sender, EventArgs e)
    {
        if (loading)
            return;
        if (!showTurbo.Checked && store.Value.Models.Any(p => p.TurboQuantEnabled))
        {
            var answer = MessageBox.Show(this,
                "TurboQuant is enabled for one or more models. Hiding the controls will turn TurboQuant off for those models. Their ordinary K/V cache settings will be preserved and become effective again.\n\nContinue?",
                "Hide TurboQuant controls",
                MessageBoxButtons.YesNo,
                MessageBoxIcon.Information);
            if (answer != DialogResult.Yes)
            {
                loading = true;
                showTurbo.Checked = true;
                loading = false;
                return;
            }
            foreach (var profile in store.Value.Models)
                profile.TurboQuantEnabled = false;
            if (Selected != null)
                turboEnabled.Checked = false;
        }
        store.Value.ShowTurboQuantControls = showTurbo.Checked;
        store.Save();
        UpdateConditionalControls();
        RefreshEstimates();
        notice.Text = showTurbo.Checked ? "TurboQuant controls are now available per model on the Model page." : "TurboQuant controls hidden; ordinary K/V settings remain unchanged.";
    }
    // The PolyStrata runtime is offered only while its experimental switch is on.
    void SyncRuntimeChoices()
    {
        if (!runtimeChoice.Items.Contains(Basalt.Runtime)) runtimeChoice.Items.Add(Basalt.Runtime);
        bool listed = runtimeChoice.Items.Contains(PolyStrata.Runtime);
        if (showPoly.Checked && !listed)
            runtimeChoice.Items.Add(PolyStrata.Runtime);
        else if (!showPoly.Checked && listed)
            runtimeChoice.Items.Remove(PolyStrata.Runtime);
    }
    void ShowPolyChanged(object? sender, EventArgs e)
    {
        if (loading)
            return;
        if (!showPoly.Checked && runtime.Active && Selected?.RuntimeId == PolyStrata.Runtime)
        {
            loading = true;
            showPoly.Checked = true;
            loading = false;
            notice.Text = "Stop the PolyStrata server before turning PolyStrata off.";
            return;
        }
        if (!showPoly.Checked)
            foreach (var p in store.Value.Models.Where(p => p.RuntimeId == PolyStrata.Runtime))
                p.RuntimeId = EngineManager.BundledRuntime;
        if (showPoly.Checked && string.IsNullOrWhiteSpace(store.Value.PolyStrataRoot) && Directory.Exists(@"C:\AI\PolyStrata"))
            polyRoot.Text = store.Value.PolyStrataRoot = @"C:\AI\PolyStrata";
        store.Value.PolyStrataEnabled = showPoly.Checked;
        store.Save();
        loading = true;
        SyncRuntimeChoices();
        if (Selected != null)
            runtimeChoice.SelectedItem = Selected.RuntimeId;
        loading = false;
        UpdateConditionalControls();
        notice.Text = showPoly.Checked
            ? PolyStrata.InstallProblem(store.Value.PolyStrataRoot) ?? "PolyStrata can now be chosen under Model runtime for the MoE models it supports."
            : "PolyStrata turned off. Models that used it are back on the bundled llama.cpp engine.";
    }
    async Task ChangeRuntime()
    {
        if (Selected == null || string.IsNullOrWhiteSpace(runtimeChoice.Text))
            return;
        if (runtime.Active)
            throw new InvalidOperationException("Stop the server before changing this model's runtime.");
        var p = Selected;
        // A Flash-Next build pinned to the experimental llama.cpp runtime may still move to PolyStrata; only the
        // bundled llama.cpp choice is redirected to the runtime that can load it.
        if (info != null && engine.RequiresExperimentalRuntime(info)
            && runtimeChoice.Text != EngineManager.FlashNextRuntime && runtimeChoice.Text != PolyStrata.Runtime && runtimeChoice.Text != Basalt.Runtime)
        {
            p.RuntimeId = EngineManager.FlashNextRuntime;
            loading = true;
            runtimeChoice.SelectedItem = p.RuntimeId;
            loading = false;
            notice.Text = info.UsesValidatedFlashNextPreset
                ? "This Flash-Next build keeps its measured experimental runtime preset. The compatible CUDA runtime remains selected."
                : "The installed bundled engine does not recognize qwen4exp. Update the engine, or keep the compatible CUDA runtime selected.";
            UpdateConditionalControls();
            UpdateStatus();
            return;
        }
        if (runtimeChoice.Text == "Bundled" && p.TurboQuantEnabled)
        {
            var answer = MessageBox.Show(this,
                "This model currently uses TurboQuant, which requires the experimental native runtime. Disable TurboQuant and restore its ordinary K/V cache settings?",
                "Change model runtime",
                MessageBoxButtons.YesNo,
                MessageBoxIcon.Information);
            if (answer != DialogResult.Yes)
            {
                loading = true;
                runtimeChoice.SelectedItem = p.RuntimeId;
                loading = false;
                return;
            }
            p.TurboQuantEnabled = false;
            turboEnabled.Checked = false;
        }
        if (runtimeChoice.Text == PolyStrata.Runtime)
        {
            string? problem = PolyStrata.InstallProblem(store.Value.PolyStrataRoot)
                ?? (info != null && !PolyStrata.Supports(info)
                    ? $"PolyStrata does not run the {info.Architecture} architecture. Dense models such as Qwen3.8-27B and NVFP4 files stay on llama.cpp."
                    : null);
            string? config = problem == null ? PolyStrata.MatchConfig(store.Value.PolyStrataRoot, p.Path) : null;
            if (problem == null && config == null)
                problem = "PolyStrata has no run config for this model yet. Run its setup for this GGUF (python setup.py --gguf-dir <folder> --no-start), then choose the runtime again.";
            if (problem != null)
            {
                loading = true;
                runtimeChoice.SelectedItem = p.RuntimeId;
                loading = false;
                notice.Text = problem;
                return;
            }
            p.PolyStrataConfig = config!;
            if (p.TurboQuantEnabled)
            {
                p.TurboQuantEnabled = false;
                turboEnabled.Checked = false;
            }
        }
        if (runtimeChoice.Text == Basalt.Runtime)
        {
            string root = basaltRoot.Text.Trim(), pack = basaltPack.Text.Trim();
            string? problem = Basalt.Problem(root, pack, info);
            if (problem != null)
            {
                loading = true; runtimeChoice.SelectedItem = p.RuntimeId; loading = false;
                notice.Text = problem; return;
            }
            store.Value.BasaltRoot = root;
            p.BasaltPack = pack;
            p.TurboQuantEnabled = false;
            turboEnabled.Checked = false;
        }
        p.RuntimeId = runtimeChoice.Text;
        backend = await engine.Resolve(store.Value.Backend, hardware, p);
        probe = await engine.Inspect(backend, p);
        unsaved = true;
        UpdateHardwareText();
        version.Text = VersionText();
        UpdateConditionalControls();
        RefreshEstimates();
        UpdateStatus();
    }
    void ShowPolicyNotice(Control source, string policy, bool futureProfiles)
    {
        if (policy == "Balanced" || !Visible)
            return;
        string scope = futureProfiles ? "New models will use this default. " : "This model will use this policy. ";
        string message = policy switch
        {
            "Relaxed" => scope + "Relaxed keeps a smaller reserve than the recommended Balanced policy.",
            "Strict" => scope + "Strict keeps more memory in reserve and can block a launch that Balanced would allow.",
            "Off" => scope + "Off disables launcher memory admission checks. The estimate remains visible, but allocation can still fail or become slow.",
            "Custom" => scope + "Custom uses the reserves and over-budget action you set below.",
            _ => ""
        };
        if (message.Length == 0)
            return;
        policyPopover?.Close();
        var screen = Screen.FromControl(source).WorkingArea;
        var anchor = source.PointToScreen(new Point(0, source.Height));
        policyPopover = new HelpPopover(message, Font, surfaceColor, foregroundColor, borderColor, screen, anchor, 2200);
        policyPopover.FormClosed += (_, _) => policyPopover = null;
        policyPopover.Show(this);
    }
    void UpdateConditionalControls()
    {
        mtpPanel.Visible = true;
        ngramPanel.Visible = true;
        bool mtpActive = acceleration.Text != "Off";
        draft.Enabled = mtpActive;
        draftPMin.Enabled = mtpActive;
        draftSampling.Enabled = mtpActive;
        draftModel.Enabled = mtpActive;
        ngram.Enabled = true;
        bool turboVisible = showTurbo.Checked;
        bool flashNext = info?.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase) == true;
        turboPanel.Visible = turboVisible;
        turboEnabled.Enabled = runtimeChoice.Text == EngineManager.FlashNextRuntime;
        // Presets are configuration choices, so users can inspect/stage them
        // before enabling TurboQuant. Only their application depends on the toggle.
        turboPreset.Enabled = turboVisible;
        turboCustomPanel.Visible = turboVisible && turboPreset.Text == "Custom";
        turboK.Enabled = turboCustomPanel.Visible && !flashNext;
        turboV.Enabled = turboCustomPanel.Visible;
        cacheK.Enabled = cacheV.Enabled = true;
        cacheKSlider.Enabled = cacheVSlider.Enabled = true;
        customMemoryPanel.Visible = memorySafety.Text == "Custom";
        cpuMoeLayers.Enabled = workingSetLimit.Enabled = moeCache.Enabled = cpuMoe.Checked && flashNext;
        // PolyStrata uses its own speculation, expert placement and RAM budget; only context and KV cache apply.
        if (runtimeChoice.Text == PolyStrata.Runtime || runtimeChoice.Text == Basalt.Runtime)
        {
            acceleration.Enabled = draft.Enabled = draftPMin.Enabled = draftSampling.Enabled = draftModel.Enabled = ngram.Enabled = false;
            turboEnabled.Enabled = turboPreset.Enabled = turboK.Enabled = turboV.Enabled = false;
            cpuMoe.Enabled = cpuMoeLayers.Enabled = workingSetLimit.Enabled = moeCache.Enabled = false;
        }
        else
        {
            acceleration.Enabled = true;
            cpuMoe.Enabled = true;
        }
        SyncEngineQuick();
    }
    void SyncEngineQuick()
    {
        bool offer = info != null && PolyStrata.Supports(info) && (showPoly.Checked || info.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase));
        engineQuick.Visible = offer;
        if (!offer || Selected == null)
            return;
        bool was = loading;
        loading = true;
        engineQuick.SelectedItem = Selected.RuntimeId == PolyStrata.Runtime ? "PolyStrata" : Selected.RuntimeId == Basalt.Runtime ? "Basalt" : "llama.cpp";
        loading = was;
    }
    void SyncContextSlider()
    {
        int current = (int)context.Value;
        int maximum = (int)context.Maximum;
        int[] landmarks = { 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 98304, 131072, 196608, 262144, 524288, 1048576 };
        contextStops = landmarks.Where(x => x <= maximum).Append(current).Distinct().OrderBy(x => x).ToList();
        bool wasLoading = loading;
        loading = true;
        contextSlider.Maximum = Math.Max(1, contextStops.Count - 1);
        contextSlider.Value = Math.Max(0, contextStops.IndexOf(current));
        loading = wasLoading;
    }
    void SyncCacheSlider(ComboBox combo, CompactTrackBar sliderControl)
    {
        int index = Array.FindIndex(cacheTypes, x => x.Equals(combo.Text, StringComparison.OrdinalIgnoreCase));
        if (index < 0)
            return;
        bool wasLoading = loading;
        loading = true;
        sliderControl.Value = index;
        loading = wasLoading;
    }
    static void EnsureComboValue(ComboBox combo, string value)
    {
        if (combo.Items.Cast<object>().All(x => !string.Equals(combo.GetItemText(x), value, StringComparison.OrdinalIgnoreCase)))
            combo.Items.Add(value);
        combo.SelectedItem = combo.Items.Cast<object>().FirstOrDefault(x => string.Equals(combo.GetItemText(x), value, StringComparison.OrdinalIgnoreCase));
    }
    void RefreshEstimates()
    {
        if (Selected == null || info == null)
        {
            memory.Text = "Memory estimate unavailable until a valid GGUF is selected.";
            compatibilitySummary.Text = "No model selected.";
            return;
        }
        var e = MemoryEstimator.Calculate(info, Selected, hardware, backend);
        bool runningCurrent = runtime.Active && runtime.LiveProfile?.Id == Selected.Id && runtime.LiveContext is > 0;
        bool tight = e.State == "Tight";
        memory.ForeColor = runningCurrent ? positiveColor : e.OverBudget ? dangerColor : tight ? cautionColor : positiveColor;
        var policy = MemoryPolicies.Resolve(Selected);
        string vramLine = e.UsesGpu
            ? $"VRAM {e.Vram:0.0}/{e.AvailableVram:0.0} GB available; {e.VramMargin:0.0} GB margin after {e.VramReserve:0.0} GB reserve"
            : "VRAM estimate not used for CPU placement";
        string vramBreakdown = e.UsesGpu
            ? $"\nEstimated VRAM: model {e.ModelVram:0.0} + KV {e.KvVram:0.0} + runtime/compute {e.RuntimeVram:0.0} GB"
            : "";
        string fit = runningCurrent ? "Model is running; its VRAM is already allocated"
            : e.OverBudget
            ? "Likely to exceed available memory"
            : tight
                ? "Tight memory margin — expected to run, but with little headroom"
                : "Within the estimated memory budget";
        string certainty = e.Approximate ? " · estimate approximate" : "";
        memory.Text = runningCurrent
            ? $"{fit} · live context {runtime.LiveContext:N0} · current free VRAM {hardware.Gpus.FirstOrDefault()?.AvailableGiB ?? 0:0.0} GB\nEstimated allocation: model {e.ModelVram:0.0} + KV {e.KvVram:0.0} + runtime/compute {e.RuntimeVram:0.0} GB. Free memory is measured after loading."
            : $"{fit}{certainty} · {policy.Name} · {vramLine}{vramBreakdown}\nRAM {e.Ram:0.0}/{e.AvailableRam:0.0} GB available; {e.RamMargin:0.0} GB margin after {e.RamReserve:0.0} GB reserve" +
            (policy.Name == "Off" ? " · Launcher checks are disabled; this estimate is informational." : "");
        contextHint.Text = runningCurrent
            ? $"Live context {runtime.LiveContext:N0} · configured context {context.Value:N0} · native limit {(info.NativeContext > 0 ? info.NativeContext.ToString("N0") : "Unknown")}."
            : $"Context {context.Value:N0} · memory recommendation ~{e.Recommended:N0} · native limit {(info.NativeContext > 0 ? info.NativeContext.ToString("N0") : "Unknown")}. Exact values are preserved; advice never changes them automatically.";
        string gpuLayers = Selected.Options.S("GpuLayers");
        if (info.Layers <= 0)
            placement.Text = "CPU placement: Unknown until model layout is available";
        else if (Selected.Options.B("CpuMoe") && backend != "CPU")
        {
            int cpuExperts = Math.Clamp(Selected.Options.I("CpuMoeLayers", info.Layers), 0, info.Layers);
            placement.Text = info.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase) && cpuExperts > 0 && cpuExperts < info.Layers
                ? $"CUDA placement: {cpuExperts} expert layers CPU / {info.Layers - cpuExperts} GPU; RAM working set capped at {Selected.Options.I("WorkingSetLimitGiB", 65)} GiB"
                : "CUDA placement: model compute + hot experts on GPU; full MoE expert store memory-mapped in RAM";
        }
        else if (gpuLayers.Equals("ALL", StringComparison.OrdinalIgnoreCase))
            placement.Text = "CPU placement: none requested; all layers on GPU";
        else if (int.TryParse(gpuLayers, out int onGpu))
            placement.Text = $"CPU placement: about {Math.Max(0, info.Layers - onGpu)} of {info.Layers} layers" + (info.FullAttentionInterval > 0 ? " (hybrid estimate)" : "");
        else
            placement.Text = "CPU placement: Unknown";
        bool mtpActive = Arguments.MtpActive(Selected, info);
        string mtpState = Selected.RuntimeId == Basalt.Runtime ? "MTP on (Basalt pack)" : Selected.Acceleration == "Auto" ? (mtpActive ? "MTP on (Auto)" : "MTP off (Auto)") : "MTP " + Selected.Acceleration;
        string ngramState = Selected.RuntimeId == Basalt.Runtime ? "Basalt suffix drafting" : Selected.Ngram == "Off" ? "N-gram off" : "N-gram " + Selected.Ngram;
        accelerationSummary.Text = $"Acceleration: {mtpState} · {ngramState}";
        var effective = Arguments.EffectiveCache(Selected, info);
        bool unsupportedFlashNextKey = effective.TurboQuant
            && info.Architecture.Equals("qwen4exp", StringComparison.OrdinalIgnoreCase)
            && effective.K.StartsWith("Turbo", StringComparison.OrdinalIgnoreCase);
        effectiveCache.Text = unsupportedFlashNextKey
            ? "Unavailable: Flash-Next indexer K requires Q8. Choose Quality-first (Q8 K / Turbo4 V)."
            : effective.TurboQuant
            ? $"Effective cache: K {effective.K} · V {effective.V} · {effective.Preset}. Ordinary K/V values are preserved."
            : $"Effective cache: K {effective.K} · V {effective.V} · TurboQuant off";
        runtimeSummary.Text = "Runtime: " + Selected.RuntimeId;
        string runtimeEvidence = runningCurrent && !restartRequired ? "✓ Current model is running on this backend" : "• Runtime/model combination not yet confirmed in this session";
        bool turboCodec = probe?.Help.Contains("turbo4", StringComparison.OrdinalIgnoreCase) == true;
        string pleEvidence = info.HasPle
            ? $"Learned PLE detected{(info.PleParameters > 0 ? $"; {info.PleParameters / 1e9:0.##}B table parameters" : "")}; independent of speculative n-gram/MTP. "
                + (new EngineCapabilities(probe?.Help ?? "").HasFlag("--tensor-read-lazy")
                    ? "Lazy tensor reads requested; architecture placement still needs allocation verification."
                    : new EngineCapabilities(probe?.Help ?? "").HasFlag("--lazy-mode")
                        ? "Upstream --lazy-mode auto reads tables over 4 GiB from disk on demand; smaller tables stay resident. Allocation still needs verification."
                        : "Table loading is controlled by this runtime; SSD/lazy placement is unverified.")
            : "No learned PLE evidence detected; future metadata layouts may require an inspector update.";
        compatibility.Text = $"✓ GGUF v{info.Version} parsed\n• Architecture metadata: {info.Architecture}\n{pleEvidence}\n✓ {backend} runtime probe passed · {Selected.RuntimeId}\n{(info.HasTemplate || template.Text.Length > 0 ? "✓ Chat template detected" : "? Chat template support unknown")}\n{(info.Mtp == "Supported" || File.Exists(Selected.DraftModel) ? "✓" : "?")} MTP: {info.Mtp}{(File.Exists(Selected.DraftModel) ? " · external draft head selected" : "")}{(Selected.Legacy && Selected.KnownGood?.B("MtpEnabled") == true ? " · imported tested preset available" : "")}\n{(Selected.Ngram == "Off" ? "• N-gram disabled" : "• N-gram selected: " + Selected.Ngram)}\n{(turboCodec ? "✓ Native TurboQuant codecs present in runtime" : "• Native TurboQuant codecs not present in selected runtime")}\n{runtimeEvidence}\n{(runningCurrent ? "✓ Running model already allocated" : (e.OverBudget ? "!" : e.Approximate ? "?" : "✓") + " " + e.State + " (estimate)")}";
        if (Selected.RuntimeId == Basalt.Runtime)
        {
            string? basaltProblem = Basalt.Problem(store.Value.BasaltRoot, Selected.BasaltPack, info);
            compatibility.Text = basaltProblem == null
                ? $"✓ GGUF architecture: {info.Architecture}\n✓ Basalt pack has vision and MTP sections\n• Basalt manages its own expert placement and memory\n{runtimeEvidence}"
                : "! Basalt: " + basaltProblem;
            compatibilitySummary.Text = basaltProblem ?? (runningCurrent ? "Basalt is running." : "Basalt pack is ready to start.");
            placement.Text = "Basalt manages GPU and RAM expert placement.";
        }
        else
        compatibilitySummary.Text = unsupportedFlashNextKey
            ? "Action needed: Flash-Next TurboQuant keys are unsupported; use Q8 keys."
            : runningCurrent ? "The selected model is running; its memory is already allocated."
            : e.OverBudget ? "Action needed: estimated memory exceeds the selected policy budget." : e.Approximate ? "Compatibility is partly estimated; expand for evidence." : "No compatibility blocker detected.";
        tips.SetToolTip(compatibility, info.MtpEvidence);
        UpdateConditionalControls();
    }
    async Task Start(bool safe)
    {
        if (Selected == null || info == null || probe == null)
            throw new InvalidOperationException("Select a valid model and wait for hardware detection.");
        CaptureProfile();
        hardware = await Task.Run(Hardware.Detect);
        UpdateHardwareText();
        bool repaired = engine.EnsureCompatibleProfile(Selected, info);
        if (repaired)
        {
            backend = await engine.Resolve(store.Value.Backend, hardware, Selected);
            probe = await engine.Inspect(backend, Selected);
            LoadProfile();
            notice.Text = "Flash-Next runtime and MTP-head selection were repaired before launch.";
        }
        store.Save();
        unsaved = false;
        bool poly = Selected.RuntimeId == PolyStrata.Runtime || Selected.RuntimeId == Basalt.Runtime;
        if (!safe && !poly) // PolyStrata budgets its own RAM/VRAM; the llama.cpp estimate does not describe it
        {
            var estimate = MemoryEstimator.Calculate(info, Selected, hardware, backend);
            var admission = MemoryPolicies.Admission(Selected, estimate);
            if (admission == MemoryAdmission.Block)
                throw new InvalidOperationException("Strict memory safety blocked this launch because the estimate exceeds the selected budget. Change the configuration or policy; no values were changed automatically.");
            if (admission == MemoryAdmission.Confirm)
            {
                var answer = MessageBox.Show(this,
                    "The current estimate exceeds the selected memory budget. The backend may fail to allocate memory or become very slow.\n\nAttempt this exact configuration without changing context, cache precision, or offload?",
                    "Memory estimate is over budget",
                    MessageBoxButtons.YesNo,
                    MessageBoxIcon.Warning);
                if (answer != DialogResult.Yes)
                {
                    notice.Text = "Launch canceled. The selected settings were preserved.";
                    return;
                }
            }
        }
        busy = true;
        UpdateStatus();
        try
        {
            if (!poly && store.Value.Lan && !Integration.FirewallMatches(engine.Executable(backend, Selected), store.Value.Port))
            {
                notice.Text = "Applying the LocalSubnet firewall rule for this engine. Windows may request administrator permission.";
                await Integration.Firewall(engine.Executable(backend, Selected), store.Value.Port);
            }
            bool qwenSync = !safe && File.Exists(store.Value.LegacyCommon) && File.Exists(store.Value.LegacySettings);
            bool qwenChanged = qwenSync && store.Value.QwenSyncSignature != Integration.Fingerprint(store.Value, Selected);
            DateTime? qwenWritten = null;
            if (qwenSync)
            {
                // Qwen Code reads its settings when it opens, and a large model can take a minute to load: tell it the
                // model now, from the profile's own model ID and context, so a window opened meanwhile lists the right
                // one. The verified values replace these once the server answers; a failure here is retried there.
                try
                {
                    await Integration.SyncQwen(store, Selected, engine.Executable(backend, Selected));
                    qwenWritten = DateTime.Now;
                }
                catch (Exception) { }
            }
            await runtime.Start(Selected, info, backend, engine, probe, safe);
            string syncWarning = "", desktopNote = "";
            if (store.Value.ModelTailscale)
                try { await ModelTailnet.Share(store.Value); store.Save(); }
                catch (Exception ex) { syncWarning = "Server is running. Tailscale sharing needs repair: " + runtime.Redact(ex.Message); }
            if (qwenSync)
            {
                try
                {
                    if (runtime.LiveModelId.Length == 0 || runtime.LiveContext is null)
                        throw new InvalidOperationException("The live model ID or effective context could not be verified through the server API.");
                    await Integration.SyncQwen(store, Selected, engine.Executable(backend, Selected), runtime.LiveModelId, runtime.LiveContext);
                    qwenWritten ??= DateTime.Now;
                    if (qwenChanged && Integration.DesktopOpenedBefore(store.Value.LegacyDesktop, qwenWritten.Value))
                        desktopNote = $"Server live. Qwen Code Desktop was already open, so it still lists the previous model: close and reopen it to use {Selected.Name}.";
                }
                catch (Exception ex) { syncWarning = "Server is running. " + runtime.Redact(ex.Message) + " Retry Sync Qwen Code settings on the Network page."; }
            }
            unsaved = false;
            restartRequired = false;
            notice.Text = safe ? "Server live with temporary safe settings; closing the launcher keeps it running." : "Server live. Closing the launcher keeps this model running; reopening reconnects to it.";
            if (runtime.Error.Length > 0)
                notice.Text = runtime.Error;
            else if (desktopNote.Length > 0)
                notice.Text = desktopNote;
            if (syncWarning.Length > 0)
                notice.Text = syncWarning;
            RefreshEstimates();
        }
        finally { busy = false; UpdateStatus(); }
    }
    void UpdateStatus()
    {
        status.Text = (runtime.Active && runtime.State.StartsWith("Running", StringComparison.Ordinal)
            ? (runtime.State.Contains("Live", StringComparison.Ordinal) ? "Live · reconnected" : "Live · running")
            : runtime.State) + (unsaved ? " · unsaved changes" : restartRequired ? " · restart required" : "");
        start.Enabled = !busy && !runtime.Active && !runtime.ExistingServer && info != null;
        restart.Enabled = !busy && runtime.Active && info != null;
        stop.Enabled = runtime.Active || !busy && runtime.CanStopExisting;
        save.Enabled = !busy && unsaved;
        models.Enabled = !busy && !runtime.Active;
        foreach (var b in mutationButtons)
            b.Enabled = !busy && !runtime.Active;
        for (int i = 0; i < 3; i++)
            tabs.TabPages[i].Enabled = !busy;
        backendChoice.Enabled = !runtime.Active && !busy;
        runtimeChoice.Enabled = Selected != null && !runtime.Active && !busy;
        network.Text = $"Bind: {(lan.Checked ? "0.0.0.0" : "127.0.0.1")}:{port.Value}\nLocal API: http://127.0.0.1:{port.Value}/v1\nLAN API: {(lan.Checked ? $"http://{Integration.LanAddress()}:{port.Value}/v1" : "Disabled")}\nServer: {runtime.State}"
            + (runtime.LiveModelId.Length > 0 ? $"\nLive model ID: {runtime.LiveModelId}" : "")
            + (runtime.LiveContext is int liveContext ? $"\nLive context per slot: {liveContext:N0}" : "");
    }
    async Task Run(Func<Task> action)
    {
        try
        {
            await action();
        }
        catch (Exception ex) { ShowError(ex); }
    }
    void ShowError(Exception ex)
    {
        notice.Text = runtime.Redact(ex.Message);
        if (Visible)
            MessageBox.Show(this, notice.Text, "llama.cpp Launcher", MessageBoxButtons.OK, MessageBoxIcon.Warning);
    }
    void BrowseModel()
    {
        using var d = new OpenFileDialog { Filter = "GGUF model|*.gguf", Multiselect = true, InitialDirectory = store.Value.ModelsDirectory };
        if (d.ShowDialog(this) == DialogResult.OK)
            _ = Run(async () => { foreach (var path in d.FileNames) await AddModel(path); });
    }
    async Task AddModel(string path)
    {
        if (runtime.Active)
            throw new InvalidOperationException("Stop the server before adding models.");
        var m = await Task.Run(() => GgufInspector.Inspect(path));
        var existing = store.Value.Models.FirstOrDefault(p => p.Path.Equals(path, StringComparison.OrdinalIgnoreCase));
        if (existing != null)
        {
            models.SelectedItem = existing;
            return;
        }
        var p = new Profile { Path = path, Name = m.Name, MemorySafety = store.Value.DefaultMemorySafety, RuntimeId = engine.RequiresExperimentalRuntime(m) ? EngineManager.FlashNextRuntime : EngineManager.BundledRuntime };
        p.Alias = "local-" + p.Id[..12];
        p.Options["NativeContextLimit"] = m.NativeContext > 0 ? m.NativeContext : 262144;
        engine.EnsureCompatibleProfile(p, m);
        MemoryEstimator.Optimize(p, m, hardware, backend);
        store.Value.Models.Add(p);
        store.Value.ActiveId = p.Id;
        await ReloadModels();
        Save();
    }
    void RemoveModel()
    {
        if (Selected == null || runtime.Active)
            return;
        store.Value.Models.Remove(Selected);
        store.Value.ActiveId = store.Value.Models.FirstOrDefault()?.Id ?? "";
        store.Save();
        _ = ReloadModels();
        notice.Text = "Removed from the launcher. The GGUF file remains in its original location.";
    }
    void BrowseFile(TextBox box, string filter)
    {
        using var d = new OpenFileDialog { Filter = filter };
        if (d.ShowDialog(this) == DialogResult.OK)
        {
            box.Text = d.FileName;
            Changed();
        }
    }
    void ApplyTheme()
    {
        bool dark = store.Value.Theme == "Dark" || (store.Value.Theme == "System" && (int?)Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1) == 0);
        if (SystemInformation.HighContrast)
        {
            windowColor = SystemColors.Window;
            surfaceColor = SystemColors.Window;
            inputColor = SystemColors.Control;
            borderColor = SystemColors.ActiveBorder;
            foregroundColor = SystemColors.WindowText;
            secondaryColor = SystemColors.GrayText;
            accentColor = SystemColors.Highlight;
            positiveColor = cautionColor = dangerColor = SystemColors.WindowText;
        }
        else
        {
            windowColor = dark ? Color.FromArgb(25, 25, 25) : Color.FromArgb(247, 247, 247);
            surfaceColor = dark ? Color.FromArgb(39, 39, 39) : Color.White;
            inputColor = dark ? Color.FromArgb(48, 48, 48) : Color.FromArgb(250, 250, 250);
            borderColor = dark ? Color.FromArgb(76, 76, 76) : Color.FromArgb(196, 196, 196);
            foregroundColor = dark ? Color.FromArgb(230, 230, 230) : Color.FromArgb(30, 30, 30);
            secondaryColor = dark ? Color.FromArgb(184, 184, 184) : Color.FromArgb(82, 82, 82);
            accentColor = dark ? Color.FromArgb(0, 120, 212) : Color.FromArgb(0, 95, 184);
            positiveColor = dark ? Color.FromArgb(113, 205, 132) : Color.FromArgb(25, 125, 54);
            cautionColor = dark ? Color.FromArgb(238, 193, 79) : Color.FromArgb(151, 103, 0);
            dangerColor = dark ? Color.FromArgb(235, 104, 104) : Color.FromArgb(180, 35, 35);
        }
        void Apply(Control c)
        {
            c.BackColor = c is TextBox or ComboBox or NumericUpDown or System.Windows.Forms.Button ? inputColor : c is TabPage ? surfaceColor : windowColor;
            c.ForeColor = c is Label label && label.Font.Size <= 9.1f ? secondaryColor : foregroundColor;
            if (c is Button b)
            {
                b.FlatAppearance.BorderColor = borderColor;
                b.FlatAppearance.MouseOverBackColor = Color.FromArgb(dark ? 62 : 232, dark ? 62 : 232, dark ? 62 : 232);
            }
            if (c is ThemedButton themed)
            {
                themed.DisabledBackColor = dark ? Color.FromArgb(52, 52, 52) : Color.FromArgb(232, 232, 232);
                themed.DisabledForeColor = dark ? Color.FromArgb(168, 168, 168) : Color.FromArgb(112, 112, 112);
                themed.DisabledBorderColor = dark ? Color.FromArgb(72, 72, 72) : Color.FromArgb(205, 205, 205);
                themed.Invalidate();
            }
            if (c is ThemedComboBox themedCombo)
            {
                themedCombo.ChromeBackColor = inputColor;
                themedCombo.ChromeForeColor = secondaryColor;
                themedCombo.ChromeBorderColor = borderColor;
                themedCombo.ChromeHoverBackColor = SystemInformation.HighContrast ? SystemColors.Highlight : dark ? Color.FromArgb(62, 62, 62) : Color.FromArgb(232, 232, 232);
                themedCombo.ChromeHoverForeColor = SystemInformation.HighContrast ? SystemColors.HighlightText : foregroundColor;
                themedCombo.ChromeHoverBorderColor = SystemInformation.HighContrast ? SystemColors.Highlight : accentColor;
                themedCombo.Invalidate();
            }
            if (c is ThemedNumericUpDown themedNumber)
            {
                themedNumber.ChromeBackColor = inputColor;
                themedNumber.ChromeForeColor = secondaryColor;
                themedNumber.ChromeBorderColor = borderColor;
                themedNumber.Invalidate();
            }
            if (c is ThemedScrollHost themedScroll)
            {
                themedScroll.TrackBackColor = windowColor;
                themedScroll.ThumbColor = dark ? Color.FromArgb(104, 104, 104) : Color.FromArgb(145, 145, 145);
                themedScroll.ThumbHoverColor = dark ? Color.FromArgb(132, 132, 132) : Color.FromArgb(112, 112, 112);
                themedScroll.Invalidate();
            }
            if (c is LinkLabel link)
            {
                link.LinkColor = accentColor;
                link.ActiveLinkColor = accentColor;
                link.VisitedLinkColor = accentColor;
            }
            foreach (Control child in c.Controls)
                Apply(child);
        }
        Apply(this);
        if (start != null)
        {
            start.BackColor = accentColor;
            start.ForeColor = Color.White;
            start.FlatAppearance.BorderColor = accentColor;
        }
        tips.BackColor = surfaceColor;
        tips.ForeColor = foregroundColor;
        tabs.HeaderColor = windowColor;
        tabs.SelectedColor = surfaceColor;
        tabs.TextColor = foregroundColor;
        tabs.MutedTextColor = secondaryColor;
        tabs.AccentColor = accentColor;
        tabs.BorderColor = borderColor;
        foreach (var bar in new[] { contextSlider, cacheKSlider, cacheVSlider })
        {
            bar.TrackColor = borderColor;
            bar.AccentColor = accentColor;
            bar.Invalidate();
        }
        NativeTheme.Apply(this, dark);
        tabs.Invalidate();
        if (info != null && Selected != null)
            RefreshEstimates();
    }
    void RestoreWindowPlacement()
    {
        var primary = Screen.PrimaryScreen!.WorkingArea;
        int width = Math.Clamp(store.Value.WindowWidth, 700, primary.Width);
        int height = Math.Clamp(store.Value.WindowHeight, 600, primary.Height);
        Rectangle desired = store.Value.WindowX == int.MinValue || store.Value.WindowY == int.MinValue
            ? new Rectangle(primary.Left + (primary.Width - width) / 2, primary.Top + (primary.Height - height) / 2, width, height)
            : new Rectangle(store.Value.WindowX, store.Value.WindowY, width, height);
        var screen = Screen.AllScreens.FirstOrDefault(s => s.WorkingArea.IntersectsWith(desired)) ?? Screen.PrimaryScreen!;
        var work = screen.WorkingArea;
        desired.Width = Math.Min(desired.Width, work.Width);
        desired.Height = Math.Min(desired.Height, work.Height);
        desired.X = Math.Clamp(desired.X, work.Left, work.Right - desired.Width);
        desired.Y = Math.Clamp(desired.Y, work.Top, work.Bottom - desired.Height);
        StartPosition = FormStartPosition.Manual;
        Bounds = desired;
        if (store.Value.WindowMaximized)
            WindowState = FormWindowState.Maximized;
    }
    void RememberWindowPlacement()
    {
        Rectangle bounds = WindowState == FormWindowState.Normal ? Bounds : RestoreBounds;
        store.Value.WindowX = bounds.X;
        store.Value.WindowY = bounds.Y;
        store.Value.WindowWidth = bounds.Width;
        store.Value.WindowHeight = bounds.Height;
        store.Value.WindowMaximized = WindowState == FormWindowState.Maximized;
    }
    async void OnClosing(object? sender, FormClosingEventArgs e)
    {
        if (closing)
            return;
        e.Cancel = true;
        closing = true;
        timer.Stop();
        ollamaTimer.Stop();                             // the Ollama API itself keeps running
        try
        {
            RememberWindowPlacement();
            CaptureProfile();
            store.Save();
            if (runtime.Active && runtime.State.StartsWith("Running", StringComparison.Ordinal))
                runtime.Detach();
            else if (runtime.Active)
            {
                await runtime.Stop();
                await CleanVisionCache(afterStop: true);
            }
        }
        catch (Exception ex)
        {
            closing = false;
            ShowError(ex);
            return;
        }
        runtime.Dispose();
        BeginInvoke(Close);
    }
    internal void DropdownsOnlyForTest(string directory, int dpi)
    {
        loading = true;
        foreach (var p in store.Value.Models) models.Items.Add(p);
        models.SelectedItem = store.Value.Models.FirstOrDefault(p => p.Id == store.Value.ActiveId);
        LoadProfile();
        loading = false;
        Show();
        VerifyDropdownsForTest(directory, dpi);
    }
    void VerifyDropdownsForTest(string directory, int dpi)
    {
        var all = new[] { models, theme, cacheK, cacheV, effort, gpu, memorySafety, customAction,
            turboPreset, turboK, turboV, acceleration, ngram, runtimeChoice, backendChoice, defaultMemorySafety };
        string savedTheme = store.Value.Theme;
        bool wasLoading = loading;
        bool timerEnabled = timer.Enabled;
        timer.Stop();
        loading = true;
        try
        {
            foreach (string palette in new[] { "Dark", "Light", "System" })
            {
                store.Value.Theme = palette;
                theme.SelectedItem = palette;
                ApplyTheme();
                foreach (var combo in all)
                {
                    var parent = combo.Parent!;
                    int index = parent.Controls.GetChildIndex(combo);
                    var cell = parent is TableLayoutPanel table ? table.GetCellPosition(combo) : default;
                    var bounds = combo.Bounds;
                    var anchor = combo.Anchor;
                    var dock = combo.Dock;
                    bool enabled = combo.Enabled;
                    var deviceDpi = typeof(Control).GetField("_deviceDpi", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!;
                    int originalDpi = combo.DeviceDpi;
                    using var host = new DropdownRenderingTests.TestHost { Text = "Dropdown regression test", ShowInTaskbar = false, AutoScaleMode = AutoScaleMode.None,
                        StartPosition = FormStartPosition.Manual, Location = new Point(20, 20), ClientSize = new Size(combo.Width + 40, combo.Height + 50), BackColor = windowColor };
                    parent.SuspendLayout();
                    try
                    {
                        combo.Dock = DockStyle.None;
                        combo.Anchor = AnchorStyles.Top | AnchorStyles.Left;
                        host.Controls.Add(combo);
                        combo.Bounds = new Rectangle(new Point(20, 15), bounds.Size);
                        combo.Enabled = true;
                        host.Show();
                        NativeTheme.Apply(host, inputColor.GetBrightness() < .5f);
                        deviceDpi.SetValue(combo, dpi);
                        combo.Width++;
                        combo.Width--;
                        Application.DoEvents();
                        DropdownRenderingTests.Verify(combo, palette + "-" + Array.IndexOf(all, combo), directory);
                    }
                    finally
                    {
                        combo.DroppedDown = false;
                        deviceDpi.SetValue(combo, originalDpi);
                        if (parent is TableLayoutPanel originalTable) originalTable.Controls.Add(combo, cell.Column, cell.Row);
                        else parent.Controls.Add(combo);
                        parent.Controls.SetChildIndex(combo, index);
                        combo.Dock = dock;
                        combo.Anchor = anchor;
                        combo.Bounds = bounds;
                        combo.Enabled = enabled;
                        parent.ResumeLayout();
                    }
                }
            }
        }
        finally
        {
            store.Value.Theme = savedTheme;
            theme.SelectedItem = savedTheme;
            ApplyTheme();
            loading = wasLoading;
            if (timerEnabled) timer.Start();
        }
    }
    void VerifyCacheInteractionForTest()
    {
        if (Selected == null || info == null) throw new InvalidOperationException("Cache interaction test needs a model.");
        var p = Selected;
        var savedOptions = p.Options.Clone();
        bool savedTurbo = p.TurboQuantEnabled, savedShow = store.Value.ShowTurboQuantControls;
        string savedRuntime = p.RuntimeId, savedNotice = notice.Text;
        bool savedUnsaved = unsaved, savedRestart = restartRequired;
        void Assert(bool condition, string message) { if (!condition) throw new InvalidOperationException("Cache interaction: " + message); }
        void EnableTurbo()
        {
            loading = true;
            showTurbo.Checked = true;
            runtimeChoice.SelectedItem = EngineManager.FlashNextRuntime;
            turboEnabled.Checked = true;
            p.RuntimeId = EngineManager.FlashNextRuntime;
            p.TurboQuantEnabled = true;
            loading = false;
            UpdateConditionalControls();
        }
        void Invoke(Control control, string method, object argument) => control.GetType().GetMethod(method,
            System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!.Invoke(control, new[] { argument });
        try
        {
            foreach (var (combo, slider, option) in new[] { (cacheK, cacheKSlider, "CacheK"), (cacheV, cacheVSlider, "CacheV") })
            {
                for (int i = 0; i < cacheTypes.Length; i++)
                {
                    EnableTurbo();
                    Assert(combo.Enabled && slider.Enabled, option + " must remain editable with TurboQuant enabled");
                    combo.DroppedDown = true;
                    Application.DoEvents();
                    Assert(combo.DroppedDown, option + " dropdown must open");
                    combo.SelectedItem = cacheTypes[i];
                    Invoke(combo, "OnSelectionChangeCommitted", EventArgs.Empty);
                    combo.DroppedDown = false;
                    Assert(slider.Value == i && p.Options.S(option) == cacheTypes[i], option + " dropdown must update slider and profile");
                    Assert(!p.TurboQuantEnabled && !Arguments.EffectiveCache(p, info).TurboQuant, "ordinary dropdown selection must become effective");
                    EnableTurbo();
                    int x = 7 + (int)Math.Round((slider.Width - 15d) * i / (cacheTypes.Length - 1));
                    Invoke(slider, "OnMouseDown", new MouseEventArgs(MouseButtons.Left, 1, x, slider.Height / 2, 0));
                    Invoke(slider, "OnMouseUp", new MouseEventArgs(MouseButtons.Left, 1, x, slider.Height / 2, 0));
                    Assert(combo.Text == cacheTypes[i] && p.Options.S(option) == cacheTypes[i] && !p.TurboQuantEnabled,
                        option + " mouse selection must work even at its existing value");
                }
                foreach (var (keyCode, expected) in new[] { (Keys.Home, 0), (Keys.Right, 1), (Keys.End, cacheTypes.Length - 1), (Keys.Left, cacheTypes.Length - 2) })
                {
                    EnableTurbo();
                    bool inputKey = (bool)slider.GetType().GetMethod("IsInputKey", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!.Invoke(slider, new object[] { keyCode })!;
                    Assert(inputKey, "slider must receive navigation key " + keyCode);
                    Invoke(slider, "OnKeyDown", new KeyEventArgs(keyCode));
                    Assert(combo.Text == cacheTypes[expected] && !p.TurboQuantEnabled, option + " keyboard selection must become effective");
                }
            }
            store.Save();
            var reloaded = new ConfigStore(store.Root, false).Value.Models.Single(x => x.Id == p.Id);
            Assert(reloaded.Options.S("CacheK") == cacheK.Text && reloaded.Options.S("CacheV") == cacheV.Text && !reloaded.TurboQuantEnabled,
                "edited cache values and ordinary mode must survive reload");
        }
        finally
        {
            p.Options = savedOptions;
            p.RuntimeId = savedRuntime;
            p.TurboQuantEnabled = savedTurbo;
            store.Value.ShowTurboQuantControls = savedShow;
            LoadProfile();
            notice.Text = savedNotice;
            unsaved = savedUnsaved;
            restartRequired = savedRestart;
            store.Save();
        }
    }
    // Test harness uses actual control layout and rendering at each scale, without changing OS settings.
    internal void RenderForTest(string dir, float scale)
    {
        hardware = Hardware.Detect();
        backend = "CUDA";
        UpdateHardwareText();
        probe = Task.Run(() => engine.Inspect("CUDA", store.Value.Models.FirstOrDefault(p => p.Id == store.Value.ActiveId))).GetAwaiter().GetResult();
        version.Text = VersionText();
        loading = true;
        foreach (var p in store.Value.Models)
            models.Items.Add(p);
        models.SelectedItem = store.Value.Models.FirstOrDefault(p => p.Id == store.Value.ActiveId);
        theme.SelectedItem = store.Value.Theme;
        backendChoice.SelectedItem = store.Value.Backend;
        port.Value = store.Value.Port;
        lan.Checked = store.Value.Lan;
        key.Text = store.Value.ApiKey;
        modelFolder.Text = store.Value.ModelsDirectory;
        if (Selected != null)
            info = GgufInspector.Inspect(Selected.Path);
        LoadProfile();
        loading = false;
        Show();
        UpdateStatus();
        PerformLayout();
        Scale(new SizeF(scale, scale));
        float fontScale = scale * 96f / DeviceDpi;
        // Set each control from its original point size once. Inherited fonts must be
        // captured first so changing the parent cannot multiply the scale twice.
        var fonts = new Dictionary<Control, Font>();
        void CaptureFonts(Control c)
        {
            fonts[c] = c.Font;
            foreach (Control child in c.Controls)
                CaptureFonts(child);
        }
        CaptureFonts(this);
        foreach (var pair in fonts)
            pair.Key.Font = new Font(pair.Value.FontFamily, pair.Value.Size * fontScale, pair.Value.Style);
        Size = new Size((int)(900 * scale), (int)(780 * scale));
        VerifyDropdownsForTest(Path.Combine(dir, "dropdowns-" + scale), (int)Math.Round(96 * scale));
        VerifyCacheInteractionForTest();
        foreach (TabPage page in tabs.TabPages)
        {
            tabs.SelectedTab = page;
            PerformLayout();
            Application.DoEvents();
            VerifyLayout(this);
            using var bmp = new Bitmap(Width, Height);
            DrawToBitmap(bmp, new Rectangle(0, 0, Width, Height));
            bmp.Save(Path.Combine(dir, $"ui-{scale:0.00}-{tabs.SelectedIndex}.png"));
        }
        if (scale == 1)
        {
            tabs.SelectedIndex = 0;
            foreach (var size in new[] { new Size(700, 600), new Size(823, 747), new Size(1000, 900) })
            {
                Size = size;
                PerformLayout();
                Application.DoEvents();
                VerifyLayout(this);
                if (size.Width >= 823)
                {
                    VerifyNoHorizontalPageScroll(this);
                    VerifyHorizontalContainment(tabs.SelectedTab!);
                }
                using var bmp = new Bitmap(Width, Height);
                DrawToBitmap(bmp, new Rectangle(0, 0, Width, Height));
                bmp.Save(Path.Combine(dir, $"ui-resize-{size.Width}.png"));
            }
            foreach (var name in new[] { "Light", "System", "Dark" })
            {
                theme.SelectedItem = name;
                PerformLayout();
                Application.DoEvents();
                VerifyLayout(this);
                using var bmp = new Bitmap(Width, Height);
                DrawToBitmap(bmp, new Rectangle(0, 0, Width, Height));
                bmp.Save(Path.Combine(dir, $"ui-theme-{name}.png"));
            }
            Size = new Size(900, 780);
            tabs.SelectedIndex = 0;
            PerformLayout();
            Application.DoEvents();
            void CaptureState(string name)
            {
                PerformLayout();
                Application.DoEvents();
                VerifyLayout(this);
                VerifyNoHorizontalPageScroll(this);
                VerifyHorizontalContainment(tabs.SelectedTab!);
                using var stateBitmap = new Bitmap(Width, Height);
                DrawToBitmap(stateBitmap, new Rectangle(0, 0, Width, Height));
                stateBitmap.Save(Path.Combine(dir, name));
            }
            loading = true;
            var renderProfile = Selected;
            string savedMemorySafety = renderProfile?.MemorySafety ?? "Balanced";
            string savedAcceleration = renderProfile?.Acceleration ?? "Off";
            string savedNgram = renderProfile?.Ngram ?? "Off";
            string savedRuntime = renderProfile?.RuntimeId ?? "Bundled";
            bool savedTurboEnabled = renderProfile?.TurboQuantEnabled ?? false;
            string savedTurboPreset = renderProfile?.TurboQuantPreset ?? "Quality-first";
            bool savedShowTurbo = store.Value.ShowTurboQuantControls;
            memorySafety.SelectedItem = "Custom";
            if (renderProfile != null) renderProfile.MemorySafety = "Custom";
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-custom-memory.png");
            tabs.SelectedIndex = 1;
            acceleration.SelectedItem = "Off";
            ngram.SelectedItem = "ngram-mod";
            if (renderProfile != null) { renderProfile.Acceleration = "Off"; renderProfile.Ngram = "ngram-mod"; }
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-advanced-ngram.png");
            acceleration.SelectedItem = "On";
            ngram.SelectedItem = "Off";
            if (renderProfile != null) { renderProfile.Acceleration = "On"; renderProfile.Ngram = "Off"; }
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-advanced-mtp.png");
            acceleration.SelectedItem = "On";
            ngram.SelectedItem = "ngram-mod";
            if (renderProfile != null) { renderProfile.Acceleration = "On"; renderProfile.Ngram = "ngram-mod"; }
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-advanced-combined.png");
            tabs.SelectedIndex = 0;
            showTurbo.Checked = true;
            store.Value.ShowTurboQuantControls = true;
            runtimeChoice.SelectedItem = "TurboQuant / Flash-Next (Experimental)";
            turboEnabled.Checked = true;
            turboPreset.SelectedItem = "Quality-first";
            memorySafety.SelectedItem = "Balanced";
            if (renderProfile != null)
            {
                renderProfile.RuntimeId = "TurboQuant / Flash-Next (Experimental)";
                renderProfile.TurboQuantEnabled = true;
                renderProfile.TurboQuantPreset = "Quality-first";
                renderProfile.MemorySafety = "Balanced";
            }
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-turboquant-quality-first.png");
            turboEnabled.Checked = false;
            turboPreset.SelectedItem = "Memory saver";
            if (renderProfile != null) { renderProfile.TurboQuantEnabled = false; renderProfile.TurboQuantPreset = "Memory saver"; }
            UpdateConditionalControls();
            if (!turboPreset.Enabled)
                throw new InvalidOperationException("TurboQuant preset must remain selectable while its per-model toggle is off.");
            RefreshEstimates();
            CaptureState("ui-turboquant-preset-staged.png");
            turboEnabled.Checked = true;
            turboPreset.SelectedItem = "Custom";
            if (renderProfile != null) { renderProfile.TurboQuantEnabled = true; renderProfile.TurboQuantPreset = "Custom"; }
            UpdateConditionalControls();
            RefreshEstimates();
            CaptureState("ui-turboquant-custom.png");
            tabs.SelectedIndex = 0;
            if (renderProfile != null)
            {
                renderProfile.MemorySafety = savedMemorySafety;
                renderProfile.Acceleration = savedAcceleration;
                renderProfile.Ngram = savedNgram;
                renderProfile.RuntimeId = savedRuntime;
                renderProfile.TurboQuantEnabled = savedTurboEnabled;
                renderProfile.TurboQuantPreset = savedTurboPreset;
            }
            store.Value.ShowTurboQuantControls = savedShowTurbo;
            memorySafety.SelectedItem = savedMemorySafety;
            acceleration.SelectedItem = savedAcceleration;
            ngram.SelectedItem = savedNgram;
            showTurbo.Checked = savedShowTurbo;
            runtimeChoice.SelectedItem = savedRuntime;
            turboEnabled.Checked = savedTurboEnabled;
            turboPreset.SelectedItem = savedTurboPreset;
            UpdateConditionalControls();
            RefreshEstimates();
            loading = false;
            PerformLayout();
            Application.DoEvents();
            if (helpButtons.Count > 0)
            {
                ShowHelp(helpButtons[0], helpButtons[0].LongHelp);
                Application.DoEvents();
                if (helpPopover != null)
                {
                    using var popupBitmap = new Bitmap(helpPopover.Width, helpPopover.Height);
                    helpPopover.DrawToBitmap(popupBitmap, new Rectangle(Point.Empty, helpPopover.Size));
                    popupBitmap.Save(Path.Combine(dir, "ui-help-popup.png"));
                    helpPopover.Close();
                }
            }
            ShowPolicyNotice(memorySafety, "Off", false);
            Application.DoEvents();
            if (policyPopover != null)
            {
                using var policyBitmap = new Bitmap(policyPopover.Width, policyPopover.Height);
                policyPopover.DrawToBitmap(policyBitmap, new Rectangle(Point.Empty, policyPopover.Size));
                policyBitmap.Save(Path.Combine(dir, "ui-policy-notice.png"));
                policyPopover.Close();
            }
        }
    }
    static void VerifyLayout(Control parent)
    {
        if (parent is TableLayoutPanel or FlowLayoutPanel)
        {
            var children = parent.Controls.Cast<Control>().Where(c => c.Visible).ToArray();
            for (int i = 0; i < children.Length; i++)
                for (int j = i + 1; j < children.Length; j++)
                    if (children[i].Bounds.IntersectsWith(children[j].Bounds))
                        throw new InvalidOperationException($"Layout overlap: {children[i].GetType().Name} '{children[i].Text}' {children[i].Bounds} / {children[j].GetType().Name} '{children[j].Text}' {children[j].Bounds}; parent {parent.GetType().Name} {parent.ClientSize}.");
        }
        foreach (Control child in parent.Controls)
            if (child.Visible)
                VerifyLayout(child);
    }
    static void VerifyNoHorizontalPageScroll(Control parent)
    {
        if (parent is Panel { AutoScroll: true } panel && panel.HorizontalScroll.Visible)
            throw new InvalidOperationException("Unexpected horizontal page scrolling at ordinary window width.");
        foreach (Control child in parent.Controls)
            if (child.Visible)
                VerifyNoHorizontalPageScroll(child);
    }
    static void VerifyHorizontalContainment(Control parent)
    {
        foreach (Control child in parent.Controls)
        {
            if (!child.Visible)
                continue;
            if (child.Left < -1 || child.Right > parent.ClientSize.Width + 1)
                throw new InvalidOperationException($"Horizontal clipping: {child.GetType().Name} '{child.Text}' accessible '{child.AccessibleName}' bounds {child.Bounds} in {parent.GetType().Name} '{parent.Text}' accessible '{parent.AccessibleName}' client {parent.ClientSize}; children: {string.Join(" | ", child.Controls.Cast<Control>().Select(c => $"{c.GetType().Name} '{c.Text}' {c.Bounds}"))}.");
            VerifyHorizontalContainment(child);
        }
    }
}
