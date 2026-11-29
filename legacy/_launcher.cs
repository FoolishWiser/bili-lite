using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;

[assembly: AssemblyTitle("bili-lite")]
[assembly: AssemblyProduct("bili-lite")]
[assembly: AssemblyDescription("B站低网速播放工具 · 神马代理 / 极简直链 / 纯净播放器")]
[assembly: AssemblyCompany("bili-lite")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyFileVersion("1.0.0.0")]
[assembly: ComVisible(false)]

class BiliLiteLauncher
{
    [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
    [DllImport("kernel32.dll")] static extern bool SetConsoleCP(uint cp);
    [DllImport("kernel32.dll")] static extern IntPtr GetConsoleWindow();

    static int Main(string[] args)
    {
        try
        {
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);

            string exeDir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            string tag = Guid.NewGuid().ToString("N").Substring(0, 8);
            string[] candidates = new string[]
            {
                Path.Combine(exeDir, ".bili-lite-run-" + tag),
                Path.Combine(Path.Combine(Path.GetTempPath(), "bili-lite-runtime"), tag)
            };

            string work = null;
            Exception last = null;
            foreach (string c in candidates)
            {
                try { Directory.CreateDirectory(c); work = c; break; }
                catch (Exception e) { last = e; }
            }
            if (work == null) { Console.Error.WriteLine("无法创建运行目录: " + (last == null ? "未知" : last.Message)); return 2; }

            string ps1 = Path.Combine(work, "bili-lite.ps1");
            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream res = asm.GetManifestResourceStream("bili-lite.ps1"))
            {
                if (res == null) { Console.Error.WriteLine("内置脚本缺失，程序损坏。"); return 2; }
                using (FileStream outFs = File.Create(ps1)) { res.CopyTo(outFs); }
            }

            var sb = new StringBuilder();
            sb.Append("-NoProfile -ExecutionPolicy Bypass -File \"").Append(ps1).Append('"');
            foreach (string a in args) sb.Append(" \"").Append(a.Replace("\"", "\\\"")).Append('"');

            var psi = new ProcessStartInfo("powershell.exe");
            psi.Arguments = sb.ToString();
            psi.UseShellExecute = false;
            psi.WorkingDirectory = exeDir;
            psi.EnvironmentVariables["BILI_LITE_ROOT"] = exeDir;
            psi.EnvironmentVariables["BILI_LITE_EXE"] = "1";

            Process proc = Process.Start(psi);
            proc.WaitForExit();
            int code = proc.ExitCode;

            try { Directory.Delete(work, true); } catch { }
            if (args.Length == 0 && GetConsoleWindow() != IntPtr.Zero)
            {
                Console.WriteLine();
                Console.Write("按任意键退出...");
                try { Console.ReadKey(true); } catch { }
            }
            return code;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("启动失败: " + ex.GetType().Name + " " + ex.Message);
            return 1;
        }
    }
}
