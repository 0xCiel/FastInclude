using Microsoft.VisualStudio;
using Microsoft.VisualStudio.Shell;
using Microsoft.VisualStudio.Shell.Interop;
using Microsoft.VisualStudio.Threading;
using System;
using System.Collections.Generic;
using System.ComponentModel.Design;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Xml;
using Task = System.Threading.Tasks.Task;

namespace FastInclude
{
    [PackageRegistration(UseManagedResourcesOnly = true, AllowsBackgroundLoading = true)]
    [ProvideMenuResource("Menus.ctmenu", 1)]
    [ProvideAutoLoad(VSConstants.UICONTEXT.SolutionExistsAndFullyLoaded_string, PackageAutoLoadFlags.BackgroundLoad)]
    [Guid(FastIncludePackage.PackageGuidString)]
    public sealed class FastIncludePackage : AsyncPackage
    {
        public const string PackageGuidString = "df1d5cfc-eab5-4cd3-85c9-4fad9660c910";

        protected override async Task InitializeAsync(CancellationToken cancellationToken, IProgress<ServiceProgressData> progress)
        {
            await this.JoinableTaskFactory.SwitchToMainThreadAsync(cancellationToken);

            var svc = (IMenuCommandService)await this.GetServiceAsync(typeof(IMenuCommandService));
            var mon = (IVsMonitorSelection)await this.GetServiceAsync(typeof(SVsShellMonitorSelection));
            var exe = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "FastInclude", "FastIncludeForVisualStudio.exe");
            var gate = new SemaphoreSlim(1, 1);
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;

            Func<Task<string>> ensure = async () =>
            {
                if (File.Exists(exe)) return exe;
                await gate.WaitAsync(this.DisposalToken).ConfigureAwait(false);
                try
                {
                    if (File.Exists(exe)) return exe;
                    Directory.CreateDirectory(Path.GetDirectoryName(exe));
                    var tmp = exe + ".download";
                    try
                    {
                        using (var wc = new WebClient())
                        {
                            wc.Headers.Add("User-Agent", "FastIncludeExtension/1.0");
                            using (this.DisposalToken.Register(wc.CancelAsync)) await wc.DownloadFileTaskAsync("https://github.com/0xCiel/FastInclude/releases/download/build/FastIncludeForVisualStudio.exe", tmp).ConfigureAwait(false);
                        }
                        File.Move(tmp, exe);
                    }
                    catch { if (File.Exists(tmp)) File.Delete(tmp); throw; }
                    return exe;
                }
                finally { gate.Release(); }
            };

            var vcxprojCache = new Dictionary<string, (DateTime Stamp, HashSet<string> Files)>(StringComparer.OrdinalIgnoreCase);
            var skipItems = new HashSet<string>(StringComparer.OrdinalIgnoreCase) {"ProjectConfiguration","ProjectReference","Reference","PackageReference","SDKReference","Analyzer","ProjectCapability","PropertyPageSchema","AvailableItemName","DesktopDebuggerPages"};

            Func<string, HashSet<string>> loadIncluded = pp =>
            {
                var stamp = File.GetLastWriteTimeUtc(pp);
                if (vcxprojCache.TryGetValue(pp, out var cached) && cached.Stamp == stamp) return cached.Files;
                var files = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                var projDir = Path.GetDirectoryName(pp) ?? "";
                try
                {
                    var settings = new XmlReaderSettings { DtdProcessing = DtdProcessing.Ignore, IgnoreComments = true, IgnoreWhitespace = true };
                    using (var fs = new FileStream(pp, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                    using (var xr = XmlReader.Create(fs, settings))
                    {
                        int igDepth = -1;
                        while (xr.Read())
                        {
                            if (xr.NodeType == XmlNodeType.Element)
                            {
                                if (xr.LocalName == "ItemGroup" && !xr.IsEmptyElement) igDepth = xr.Depth;
                                else if (igDepth >= 0 && xr.Depth == igDepth + 1 && !skipItems.Contains(xr.LocalName))
                                {
                                    var inc = xr.GetAttribute("Include");
                                    if (string.IsNullOrWhiteSpace(inc) || inc.IndexOf('*') >= 0 || inc.IndexOf('?') >= 0) continue;
                                    inc = inc.Replace("$(MSBuildProjectDirectory)", projDir).Replace("$(ProjectDir)", projDir);
                                    if (inc.IndexOf('$') >= 0) continue;
                                    try { files.Add(Path.GetFullPath(Path.Combine(projDir, inc))); }
                                    catch { }
                                }
                            }
                            else if (xr.NodeType == XmlNodeType.EndElement && xr.Depth == igDepth)
                            {
                                igDepth = -1;
                            }
                        }
                    }
                }
                catch { }
                vcxprojCache[pp] = (stamp, files);
                return files;
            };

            Func<List<(string P, string F, bool M)>> read = () =>
            {
                ThreadHelper.ThrowIfNotOnUIThread();
                var res = new List<(string P, string F, bool M)>();
                var pairs = new List<(IVsHierarchy H, uint I)>();
                IntPtr hp = IntPtr.Zero, cp = IntPtr.Zero;
                try
                {
                    if (mon.GetCurrentSelection(out hp, out uint sid, out IVsMultiItemSelect ms, out cp) == VSConstants.S_OK)
                    {
                        if (sid == VSConstants.VSITEMID_SELECTION && ms != null)
                        {
                            if (ms.GetSelectionInfo(out uint cnt, out int _) == VSConstants.S_OK && cnt > 0)
                            {
                                var arr = new VSITEMSELECTION[cnt];
                                if (ms.GetSelectedItems(0, cnt, arr) == VSConstants.S_OK) foreach (var sel in arr) pairs.Add((sel.pHier, sel.itemid));
                            }
                        }
                        else if (hp != IntPtr.Zero) pairs.Add((Marshal.GetObjectForIUnknown(hp) as IVsHierarchy, sid));
                    }
                }
                finally { if (hp != IntPtr.Zero) Marshal.Release(hp); if (cp != IntPtr.Zero) Marshal.Release(cp); }

                foreach (var (h, i) in pairs)
                {
                    if (h == null || i == VSConstants.VSITEMID_ROOT || i == VSConstants.VSITEMID_NIL || i == VSConstants.VSITEMID_SELECTION || !(h is IVsProject pr) || pr.GetMkDocument(VSConstants.VSITEMID_ROOT, out string pp) != VSConstants.S_OK || string.IsNullOrEmpty(pp) || !pp.EndsWith(".vcxproj", StringComparison.OrdinalIgnoreCase) || h.GetCanonicalName(i, out string fp) != VSConstants.S_OK || string.IsNullOrEmpty(fp) || (!File.Exists(fp) && !Directory.Exists(fp))) continue;
                    if (Directory.Exists(fp))
                    {
                        var included = loadIncluded(pp);
                        var dir = Path.GetFullPath(fp);
                        dir = dir.Length > 3 ? dir.TrimEnd('\\', '/') : dir;
                        var prefix = dir.TrimEnd('\\', '/') + Path.DirectorySeparatorChar;
                        var pri = new VSDOCUMENTPRIORITY[1];
                        bool hasIncluded = false;
                        foreach (var incPath in included)
                        {
                            if (incPath.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) && File.Exists(incPath) && pr.IsDocumentInProject(incPath, out int found, pri, out _) == VSConstants.S_OK && found != 0)
                            {
                                hasIncluded = true;
                                break;
                            }
                        }
                        bool hasExcluded = false;
                        try
                        {
                            foreach (var diskFile in Directory.EnumerateFiles(dir, "*", SearchOption.AllDirectories))
                            {
                                if (!included.Contains(diskFile) && (pr.IsDocumentInProject(diskFile, out int found, pri, out _) != VSConstants.S_OK || found == 0))
                                {
                                    hasExcluded = true;
                                    break;
                                }
                            }
                        }
                        catch { }
                        if (hasExcluded) res.Add((pp, fp, false));
                        if (hasIncluded) res.Add((pp, fp, true));
                        continue;
                    }
                    var mem = h.GetProperty(i, (int)__VSHPROPID.VSHPROPID_IsNonMemberItem, out object nm) == VSConstants.S_OK && nm is bool nb ? !nb : h.GetProperty(i, (int)__VSHPROPID.VSHPROPID_ExtObject, out object eo) == VSConstants.S_OK && eo != null;
                    res.Add((pp, fp, mem));
                }
                return res;
            };

            foreach (var exclude in new[] { false, true })
            {
                var cmd = new OleMenuCommand((s, e) =>
                {
                    ThreadHelper.ThrowIfNotOnUIThread();
                    var groups = read().Where(x => x.M == exclude).GroupBy(x => x.P, StringComparer.OrdinalIgnoreCase).Select(g => (Project: g.Key, Paths: g.Select(x => x.F).Distinct(StringComparer.OrdinalIgnoreCase).ToList())).ToList();
                    if (groups.Count == 0) return;

                    _ = this.JoinableTaskFactory.RunAsync(async () =>
                    {
                        await TaskScheduler.Default;
                        string err = null;
                        try
                        {
                            var path = await ensure().ConfigureAwait(false);
                            foreach (var grp in groups)
                            {
                                var psi = new ProcessStartInfo
                                {
                                    FileName = path,
                                    Arguments = (exclude ? "-e " : "") + "\"" + grp.Project + "\" " + string.Join(" ", grp.Paths.Select(q => "\"" + (q.Length > 3 ? q.TrimEnd('\\', '/') : q) + "\"")),
                                    WorkingDirectory = Path.GetDirectoryName(grp.Project),
                                    UseShellExecute = false,
                                    CreateNoWindow = true,
                                    RedirectStandardOutput = true,
                                    RedirectStandardError = true,
                                    StandardOutputEncoding = Encoding.UTF8,
                                    StandardErrorEncoding = Encoding.UTF8
                                };
                                using (var proc = Process.Start(psi))
                                {
                                    var o = proc.StandardOutput.ReadToEndAsync();
                                    var er = proc.StandardError.ReadToEndAsync();
                                    await Task.Run(() => proc.WaitForExit()).ConfigureAwait(false);
                                    var txt = ((await o.ConfigureAwait(false)) + Environment.NewLine + (await er.ConfigureAwait(false))).Trim();
                                    if (proc.ExitCode != 0) { err = string.IsNullOrWhiteSpace(txt) ? "FastInclude exited with code " + proc.ExitCode : txt; break; }
                                }
                            }
                        }
                        catch (Exception ex) { err = ex.Message; }

                        await this.JoinableTaskFactory.SwitchToMainThreadAsync();
                        if (err != null) VsShellUtilities.ShowMessageBox(this, err, "Fast Include", OLEMSGICON.OLEMSGICON_WARNING, OLEMSGBUTTON.OLEMSGBUTTON_OK, OLEMSGDEFBUTTON.OLEMSGDEFBUTTON_FIRST);
                        else if (GetGlobalService(typeof(SVsStatusbar)) is IVsStatusbar bar) bar.SetText(exclude ? "Fast Exclude: done" : "Fast Include: done");
                    });
                }, new CommandID(new Guid("7b3e9a42-5c1d-4e8f-9a67-2d4f8c1b6e03"), exclude ? 0x0101 : 0x0100));

                cmd.BeforeQueryStatus += (s, e) =>
                {
                    ThreadHelper.ThrowIfNotOnUIThread();
                    var vis = read().Any(x => x.M == exclude);
                    cmd.Visible = vis;
                    cmd.Enabled = vis;
                };

                svc.AddCommand(cmd);
            }

            _ = this.JoinableTaskFactory.RunAsync(async () =>
            {
                await TaskScheduler.Default;
                try { await ensure().ConfigureAwait(false); } catch { }
            });
        }
    }
}