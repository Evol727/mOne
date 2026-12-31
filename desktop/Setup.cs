using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading.Tasks;
using System.Windows.Forms;

[assembly: AssemblyTitle("mOne Setup")]
[assembly: AssemblyVersion("0.5.0.0")]

internal sealed class Setup : Form
{
    const string DesktopExe = @"desktop\mOne.Desktop.exe";
    static readonly bool Chinese = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "zh";
    static string T(string zh, string en) { return Chinese ? zh : en; }
    static Stream Resource(string name) { return Assembly.GetExecutingAssembly().GetManifestResourceStream(name); }
    static readonly string ParentFolder = Path.Combine(Environment.GetFolderPath(
        Environment.SpecialFolder.LocalApplicationData), "Programs", "mOne");
    readonly string folder = Path.Combine(ParentFolder, "0.5.0-" + Guid.NewGuid().ToString("N").Substring(0, 8));
    readonly Label heading = new Label(), info = new Label();
    readonly Button next = new Button(), cancel = new Button();
    readonly CheckBox desktop = new CheckBox();
    readonly ProgressBar progress = new ProgressBar();
    bool running, ready;

    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length == 1 && args[0] == "--verify") {
            try { Extract(null); return 0; } catch { return 1; }
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new Setup());
        return 0;
    }

    // Only unpack the compiler-embedded payload. Verify before writing any files.
    internal static void Extract(string destination)
    {
        using (Stream stream = Resource("package.zip"))
        using (var expected = new StreamReader(Resource("package.sha256")))
        using (var sha = SHA256.Create()) {
            string actual = BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
            if (actual != expected.ReadToEnd().Trim()) throw new InvalidDataException("Invalid package checksum.");
            stream.Position = 0;
            using (var zip = new ZipArchive(stream, ZipArchiveMode.Read)) {
                var paths = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                foreach (var entry in zip.Entries) {
                    string name = entry.FullName.Replace('/', '\\');
                    foreach (string part in name.Split('\\')) {
                        if (part.Length == 0 || part.TrimEnd(' ', '.') != part ||
                            part.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)
                            throw new InvalidDataException("Invalid file path.");
                    }
                    if (!paths.Add(name)) throw new InvalidDataException("Duplicate file.");
                }
                foreach (string required in new[] { DesktopExe, "mOne.exe", @"desktop\WebView2Loader.dll",
                    @"desktop\Microsoft.Web.WebView2.Core.dll", @"desktop\Microsoft.Web.WebView2.WinForms.dll" })
                    if (!paths.Contains(required)) throw new InvalidDataException(required);
                if (destination != null) {
                    if (Directory.Exists(destination) || File.Exists(destination)) throw new IOException(destination);
                    NewFolder(destination);
                }
                foreach (var entry in zip.Entries) {
                    if (destination == null) {
                        using (var streamIn = entry.Open()) streamIn.CopyTo(Stream.Null);
                        continue;
                    }
                    var parts = entry.FullName.Replace('/', '\\').Split('\\');
                    string path = destination;
                    for (int i = 0; i < parts.Length - 1; ++i) {
                        path = Path.Combine(path, parts[i]);
                        NewFolder(path);
                    }
                    path = Path.Combine(path, parts[parts.Length - 1]);
                    using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    using (var input = entry.Open()) {
                        input.CopyTo(output);
                        if (output.Length != entry.Length) throw new InvalidDataException(entry.FullName);
                    }
                }
            }
        }
    }

    static void NewFolder(string path)
    {
        if ((Directory.CreateDirectory(path).Attributes & FileAttributes.ReparsePoint) != 0)
            throw new IOException(path);
    }

    internal static void Shortcut(string where, string target)
    {
        if (String.IsNullOrEmpty(where)) throw new DirectoryNotFoundException();
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell", true));
        string temp = Path.Combine(target, Guid.NewGuid().ToString("N") + ".lnk");
        dynamic link = shell.CreateShortcut(temp);
        link.TargetPath = Path.Combine(target, DesktopExe);
        link.WorkingDirectory = target;
        link.Description = "mOne";
        link.Save();
        string name = "mOne.lnk";
        if (File.Exists(Path.Combine(where, name)))
            name = "mOne (" + Path.GetFileName(target) + ").lnk";
        File.Move(temp, Path.Combine(where, name));
    }

    static bool WebViewPresent()
    {
        foreach (var key in new[] { Environment.SpecialFolder.ProgramFilesX86, Environment.SpecialFolder.ProgramFiles,
            Environment.SpecialFolder.LocalApplicationData }) {
            var root = Path.Combine(Environment.GetFolderPath(key), @"Microsoft\EdgeWebView\Application");
            try {
                if (Directory.Exists(root))
                    foreach (var dir in Directory.GetDirectories(root))
                        if (File.Exists(Path.Combine(dir, "msedgewebview2.exe"))) return true;
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
        return false;
    }

    Setup()
    {
        Text = T("安装 mOne", "Install mOne");
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Microsoft YaHei UI", 9.5f);
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        BackColor = Color.White;
        ForeColor = Color.FromArgb(28, 38, 57);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(520, 322);
        var image = new PictureBox {Image = Icon.ToBitmap(), SizeMode = PictureBoxSizeMode.Zoom};
        image.SetBounds(28, 29, 38, 38);
        heading.SetBounds(76, 26, 420, 48);
        heading.Text = T("安装 mOne", "Install mOne");
        heading.Font = new Font(Font.FontFamily, 16, FontStyle.Bold);
        info.SetBounds(28, 88, 462, 98);
        info.ForeColor = Color.FromArgb(69, 83, 103);
        info.Text = T("仅安装到当前账户，添加开始菜单快捷方式。", "For this account only. Adds a Start menu shortcut.") + "\n\n" + folder;
        desktop.SetBounds(30, 183, 450, 28);
        desktop.Text = T("创建桌面快捷方式", "Create a desktop shortcut");
        desktop.Checked = true;
        progress.SetBounds(30, 220, 458, 6);
        progress.Visible = false;
        progress.Style = ProgressBarStyle.Marquee;
        var runtime = new LinkLabel {Text = T("未检测到 WebView2，查看运行时下载", "WebView2 not detected. Get the runtime"),
            Visible = !WebViewPresent() };
        runtime.SetBounds(30, 230, 450, 22);
        runtime.LinkClicked += delegate {
            try { Process.Start("https://developer.microsoft.com/microsoft-edge/webview2/"); }
            catch (Exception error) { MessageBox.Show(this, error.Message, "WebView2"); }
        };
        next.SetBounds(364, 259, 126, 38);
        next.FlatStyle = FlatStyle.Flat;
        next.BackColor = Color.FromArgb(37, 96, 214);
        next.ForeColor = Color.White;
        next.Text = T("安装", "Install");
        next.Click += Install;
        cancel.SetBounds(253, 259, 102, 38);
        cancel.FlatStyle = FlatStyle.Flat;
        cancel.FlatAppearance.BorderSize = 0;
        cancel.Text = T("取消", "Cancel");
        cancel.Click += delegate { Close(); };
        FormClosing += (s,e) => e.Cancel = running;
        AcceptButton = next;
        CancelButton = cancel;
        Controls.AddRange(new Control[] {image, heading, info, desktop, progress, runtime, next, cancel});
    }

    async void Install(object sender, EventArgs e)
    {
        if (running) return;
        if (ready) {
            try {
                Process.Start(new ProcessStartInfo(Path.Combine(folder, DesktopExe)) { WorkingDirectory = folder, UseShellExecute = false });
                Close();
            } catch (Exception error) { MessageBox.Show(this, error.Message, "mOne"); }
            return;
        }
        running = true;
        progress.Visible = true;
        next.Enabled = cancel.Enabled = desktop.Enabled = false;
        heading.Text = T("正在安装…", "Installing…");
        try {
            await Task.Run(() => { NewFolder(ParentFolder); Extract(folder); });
            ready = true;
            next.Text = T("打开 mOne", "Open mOne");
            heading.Text = T("安装完成", "Installed");
            info.Text = folder;
            try {
                Shortcut(Environment.GetFolderPath(Environment.SpecialFolder.Programs), folder);
                if (desktop.Checked) Shortcut(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), folder);
                desktop.Visible = false;
            } catch (Exception) {
                info.Text = T("未完成快捷方式创建，可以直接打开", "Shortcut unavailable. Open directly") + "\n" + Path.Combine(folder, DesktopExe);
            }
        } catch (Exception error) {
            heading.Text = T("未能完成安装", "Installation failed");
            info.Text = error.Message + "\n" + folder;
            next.Visible = false;
        } finally {
            running = progress.Visible = false;
            cancel.Text = T("关闭", "Close");
            next.Enabled = cancel.Enabled = true;
        }
    }
}
