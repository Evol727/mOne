using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

[assembly: AssemblyTitle("mOne")]
[assembly: AssemblyVersion("0.5.0.0")]

internal sealed class Window : Form
{
    readonly WebView2 view = new WebView2();
    readonly Process engine = new Process();
    readonly JavaScriptSerializer json = new JavaScriptSerializer();
    StreamWriter input;
    bool closing;
    bool loaded;
    NotifyIcon taskIcon;
    readonly Timer noticeTimeout = new Timer { Interval = 30000 };

    [STAThread]
    static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new Window());
    }

    Window()
    {
        Text = "mOne";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        bool dark = InitialTheme();
        BackColor = dark ? Color.FromArgb(23, 25, 29) : Color.White;
        view.DefaultBackgroundColor = BackColor;
        HandleCreated += delegate { FrameTheme(dark); };
        StartPosition = FormStartPosition.CenterScreen;
        var area = Screen.PrimaryScreen.WorkingArea;
        using (var g = CreateGraphics()) {
            var scale = g.DpiX / 96f;
            MinimumSize = new Size((int)(710*scale), (int)(510*scale));
            Size = new Size(Math.Min((int)(1200*scale), area.Width),
                            Math.Min((int)(810*scale), area.Height));
        }
        view.Dock = DockStyle.Fill;
        // The composer handles dropped files. Navigation stays blocked below.
        view.AllowExternalDrop = true;
        Controls.Add(view);
        Shown += Start;
        FormClosing += delegate {
            closing = true;
            noticeTimeout.Dispose();
            if (taskIcon != null) taskIcon.Dispose();
            if (input != null) input.Dispose(); // EOF cancels any pending job in Rust
            view.Dispose();
        };
    }

    bool InitialTheme()
    {
        try {
            string dir = Environment.GetEnvironmentVariable("FON_STATE_DIR");
            if (String.IsNullOrEmpty(dir) || !Path.IsPathRooted(dir))
                dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "fon");
            var file = new FileInfo(Path.Combine(dir, "desktop-ui.json"));
            if (file.Exists && file.Length <= 4096 && (file.Attributes & FileAttributes.ReparsePoint) == 0) {
                var prefs = json.Deserialize<Dictionary<string,object>>(File.ReadAllText(file.FullName));
                object theme;
                if (prefs.TryGetValue("theme", out theme) && ("dark".Equals(theme) || "light".Equals(theme)))
                    return "dark".Equals(theme);
            }
            return Object.Equals(0, Microsoft.Win32.Registry.GetValue(
                @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme", 1));
        } catch { return false; }
    }

    [System.Runtime.InteropServices.DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

    void FrameTheme(bool dark)
    {
        BackColor = dark ? Color.FromArgb(23, 25, 29) : Color.White;
        view.DefaultBackgroundColor = BackColor;
        int value = dark ? 1 : 0;
        if (DwmSetWindowAttribute(Handle, 20, ref value, 4) != 0)
            DwmSetWindowAttribute(Handle, 19, ref value, 4);
    }

    static string Document()
    {
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("index.html"))
        using (var reader = new StreamReader(stream, Encoding.UTF8))
            return reader.ReadToEnd();
    }

    void Fail(string message)
    {
        if (closing) return;
        MessageBox.Show(this, message + "\n\nmOne.exe studio --terminal", "mOne",
            MessageBoxButtons.OK, MessageBoxIcon.Warning);
        Close();
    }

    async void Start(object sender, EventArgs args)
    {
        try {
            string exe = Path.GetFullPath(Path.Combine(Application.StartupPath, "..", "mOne.exe"));
            engine.StartInfo = new ProcessStartInfo(exe, "__desktop") {
                CreateNoWindow = true, UseShellExecute = false, RedirectStandardInput = true,
                RedirectStandardOutput = true, StandardOutputEncoding = new UTF8Encoding(false)
            };
            engine.OutputDataReceived += delegate(object s, DataReceivedEventArgs e) {
                if (closing || !IsHandleCreated) return;
                try {
                    BeginInvoke((Action)delegate {
                        if (closing) return;
                        if (e.Data == null) { Fail("mOne 工作进程已退出。"); return; }
                        Send(e.Data);
                    });
                } catch (InvalidOperationException) { }
            };
            engine.Start();
            input = new StreamWriter(engine.StandardInput.BaseStream, new UTF8Encoding(false));
            input.AutoFlush = true;
            engine.BeginOutputReadLine();

            var store = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                                     "mOne", "WebView");
            var environment = await CoreWebView2Environment.CreateAsync(null, store);
            if (closing) return;
            await view.EnsureCoreWebView2Async(environment);
            if (closing) return;
            var web = view.CoreWebView2;
            web.Settings.AreHostObjectsAllowed = false;
            web.Settings.AreDefaultContextMenusEnabled = false;
            web.Settings.AreDevToolsEnabled = false;
            web.Settings.AreBrowserAcceleratorKeysEnabled = false;
            web.Settings.IsGeneralAutofillEnabled = false;
            web.Settings.IsPasswordAutosaveEnabled = false;
            web.Settings.IsStatusBarEnabled = false;
            web.Settings.IsZoomControlEnabled = false;
            web.Settings.IsWebMessageEnabled = true;
            web.NewWindowRequested += (s,e) => e.Handled = true;
            web.PermissionRequested += (s,e) => e.State = CoreWebView2PermissionState.Deny;
            web.NavigationStarting += delegate(object s, CoreWebView2NavigationStartingEventArgs e) {
                // NavigateToString starts with an internal data URI, then
                // commits as about:blank. Only allow that initial document.
                if (loaded || e.IsUserInitiated || e.IsRedirected ||
                    (e.Uri != "about:blank" && !e.Uri.StartsWith("data:text/html", StringComparison.OrdinalIgnoreCase)))
                    e.Cancel = true;
                else loaded = true;
            };
            web.WebMessageReceived += Receive;
            string html = Document();
            if (BackColor.GetBrightness() < 0.5f)
                html = html.Replace("<html lang=", "<html data-dark lang=");
            web.NavigateToString(html);
        } catch (Exception e) {
            Fail("请检查 mOne 文件是否齐全、是否已安装 Microsoft Edge WebView2。\n" + e.Message);
        }
    }

    void Send(string response)
    {
        if (loaded && !closing && view.CoreWebView2.Source == "about:blank")
            view.CoreWebView2.PostWebMessageAsJson(response);
    }

    // Only fixed status strings leave the workbench. Never put a project name,
    // file path, member or task text on the Windows lock screen.
    void TaskNotice(Dictionary<string, object> request)
    {
        if (WindowState != FormWindowState.Minimized && ContainsFocus) return;
        try {
            if (taskIcon == null) {
                taskIcon = new NotifyIcon { Icon = Icon, Text = "mOne" };
                noticeTimeout.Tick += delegate {
                    noticeTimeout.Stop();
                    taskIcon.Visible = false;
                };
                taskIcon.BalloonTipClicked += delegate {
                    if (closing) return;
                    if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
                    Activate();
                    Send("{\"event\":\"openTasks\"}");
                };
            }
            bool en = true.Equals(request["english"]);
            string message = en ? "Tasks finished. Open the task list." : "任务已结束，点击查看任务列表。";
            if (true.Equals(request["failed"]))
                message = en ? "A task needs attention." : "有任务需要检查，点击查看。";
            else if (true.Equals(request["review"]))
                message = en ? "Changes are ready for review." : "有改动待审查，点击查看。";
            taskIcon.Visible = true;
            taskIcon.ShowBalloonTip(6000, "mOne", message, ToolTipIcon.Info);
            noticeTimeout.Stop();
            noticeTimeout.Start();
        } catch (Exception) {
            // A suppressed or unavailable notification must not close the worker.
            Debug.WriteLine("Desktop notification unavailable.");
        }
    }

    void Receive(object sender, CoreWebView2WebMessageReceivedEventArgs e)
    {
        if (!loaded || closing || e.Source != "about:blank" || view.CoreWebView2.Source != "about:blank") return;
        try {
            var text = e.TryGetWebMessageAsString();
            if (Encoding.UTF8.GetByteCount(text) > 256 * 1024 || text.IndexOfAny(new char[]{'\r','\n'}) >= 0) return;
            var request = json.Deserialize<Dictionary<string, object>>(text);
            if (request["cmd"] as string == "frameTheme") {
                FrameTheme(true.Equals(request["dark"]));
            } else if (request["cmd"] as string == "taskNotice") {
                TaskNotice(request);
            } else if (request["cmd"] as string == "browse") {
                using (var folder = new FolderBrowserDialog()) {
                    folder.Description = "mOne · 选择本地项目 / Choose a project";
                    folder.ShowNewFolderButton = true;
                    var selected = folder.ShowDialog(this) == DialogResult.OK ? folder.SelectedPath : null;
                    Send(json.Serialize(new {id=request["id"],data=selected}));
                }
            } else {
                input.WriteLine(text);
            }
        } catch (Exception) { Fail("mOne 无法连接工作进程。"); }
    }
}
