using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Forms;
using System.Web.Script.Serialization;
using System.Collections.Generic;
using System.Text;

public class SwiftWindow : Form {
 readonly Color ink=Color.FromArgb(22,38,55), muted=Color.FromArgb(78,98,117), teal=Color.FromArgb(0,108,94);
 TextBox source,output;
 Label detected,disk,status,clock;
 Button start,browse,folder,launch,serve,choose;
 ProgressBar bar;
 ComboBox quality;
 Upgrade engine; bool active,done;
 string destination,stock,settingsPath=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"LlamaLauncher","settings.json");
 Stopwatch watch=new Stopwatch();
 JavaScriptSerializer json=new JavaScriptSerializer();
 public class Settings { public string BasaltRoot, ModelsDirectory; public Entry[] Models; }
 public class Entry {public string BasaltPack,Path;}
 Settings installed=new Settings();
 public static string Config(string file,int context){
  return new JavaScriptSerializer().Serialize(new { version=2, models=new[]{new Dictionary<string,object>{{"model",file},{"alias","swift-heretic"},{"max-context",context},{"kv","int8"},{"drafter","mtp"},{"max-running",1},{"vision","dynamic"},{"vram-reserve-mib",1024},{"ple-io","direct"}}},server=new {host="127.0.0.1",port=8080}});
 }
 public static string Profiles(string file,string original,string root,int context){
  Func<string,string,string,object> entry=(id,name,pack)=>new {Id=id,Name=name,Alias=id,Path=pack,BasaltPack=pack,RuntimeId="Basalt",Options=new {ContextSize=context,CacheK="Q8_0",CacheV="Q8_0",Thinking=true,ParallelSlots=1,Temperature=0.7,TopP=0.95,TopK=20,MinP=0.0,RepeatPenalty=1.0,MaxOutputTokens=4096}};
  return new JavaScriptSerializer().Serialize(new {SchemaVersion=2,WelcomeDone=true,CheckUpdatesOnOpen=false,Port=8080,Lan=false,ActiveId="swift-heretic",BasaltRoot=root,ModelsDirectory=Path.GetDirectoryName(file),Models=new[]{entry("swift-heretic","Swift + Heretic",file),entry("qwen4-stock","Qwen4 Stock",original)}});
 }
 T Add<T>(T c,int x,int y,int w,int h) where T:Control {c.SetBounds(x,y,w,h);Controls.Add(c);return c;}
 Label L(string s,int x,int y,int w,int h,float pt,Color color,bool bold=false){
  return Add(new Label{Text=s,Font=new Font("Segoe UI",pt,bold?FontStyle.Bold:FontStyle.Regular),ForeColor=color,AutoEllipsis=true,UseMnemonic=false},x,y,w,h);
 }
 Button B(string s,int x,int y,int w,int h,EventHandler action,bool accent=false){
  var b=Add(new Button{Text=s,FlatStyle=FlatStyle.Flat,BackColor=accent?teal:Color.FromArgb(226,235,238),ForeColor=accent?Color.White:ink,Font=new Font("Segoe UI",accent?12:10,FontStyle.Bold),Cursor=Cursors.Hand,UseVisualStyleBackColor=false},x,y,w,h);
  b.FlatAppearance.BorderSize=0;b.Click+=action;return b;
 }
 TextBox Box(int y){return Add(new TextBox{ReadOnly=true,BorderStyle=BorderStyle.FixedSingle,BackColor=Color.White,Font=new Font("Segoe UI",11),ForeColor=ink},32,y,529,32);}
 public SwiftWindow(){
  Text="Swift Upgrade Kit";BackColor=Color.FromArgb(248,250,251);Font=new Font("Segoe UI",10);
  AutoScaleMode=AutoScaleMode.None;StartPosition=FormStartPosition.CenterScreen;FormBorderStyle=FormBorderStyle.FixedSingle;MaximizeBox=false;
  ClientSize=new Size(718,605);Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
  L("BASALT   /   QWEN4  35B-A3B",32,24,470,22,10,teal,true);
  L("OFFLINE    •    x64",562,24,135,22,10,muted,true);
  L("Swift Upgrade Kit",29,47,650,49,25,ink,true);
  L("Create a separate Swift + Heretic model. Your original stays in place.",32,98,655,28,11,muted);
  L("Stock model",32,145,360,25,10,ink,true);
  source=Box(171);browse=B("Browse…",573,168,112,34,Pick);
  detected=L("Looking in your model folders…",32,205,655,39,9.5f,muted);
  L("Output",32,249,360,23,10,ink,true);
  output=Box(274);choose=B("Change…",573,271,112,34,Choose);
  disk=L("Allow 32.04 GiB of free space on an NTFS drive.",32,308,655,32,9.5f,muted);
  L("Quality and context",32,345,325,22,10,ink,true);
  quality=Add(new ComboBox{DropDownStyle=ComboBoxStyle.DropDownList,Font=new Font("Segoe UI",10.5f)},32,372,653,32);
  quality.Items.AddRange(new[]{"Full projections   /   32K context   /   Recommended for 12 GB VRAM","Full projections   /   8K context   /   Lower memory"});quality.SelectedIndex=0;
  status=L("Choose your existing NVFP4 pack.",32,425,653,28,11,ink,true);
  bar=Add(new ProgressBar{Maximum=1000,Style=ProgressBarStyle.Continuous},32,459,653,12);
  clock=L("The kit will verify the original before writing.",32,481,653,33,10,muted);
  start=B("Upgrade",32,526,653,51,Begin,true);start.Enabled=false;
  folder=B("Open Folder",32,526,151,51,delegate{Safe(()=>Process.Start("explorer.exe","/select,\""+destination+"\""));});
  launch=B("Use in Launcher",193,526,219,51,OpenLauncher,true);
  serve=B("Start Basalt",422,526,150,51,RunServer);
  var reset=B("Back",582,526,103,51,delegate{Ready(false);RefreshInput();});reset.Name="Back";
  Ready(false);
  FormClosing+=(s,e)=>{if(active){engine.Cancel=true;e.Cancel=true;status.Text="Stopping safely. Close after the current block finishes."; }};
  Shown+=async delegate{
   string found=await Task.Run(()=>Scan());
   if(IsDisposed||source.Text.Length!=0)return;
   if(found!=null)SetSource(found);else detected.Text="No stock pack found. Browse to your existing .basalt file.";
  };
 }
 void Ready(bool ok){
  done=ok;folder.Visible=launch.Visible=serve.Visible=Controls["Back"].Visible=ok;
  start.Visible=!ok;choose.Enabled=browse.Enabled=quality.Enabled=!ok;
 }
 string Scan(){
  try{if(File.Exists(settingsPath))installed=json.Deserialize<Settings>(File.ReadAllText(settingsPath))??new Settings();}catch{}
  var dirs=new List<string>{Upgrade.Root,Path.GetDirectoryName(Upgrade.Root.TrimEnd('\\')),installed.ModelsDirectory,@"C:\Models",@"D:\Models",@"E:\Models"};
  var user=Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
  foreach(string n in new[]{"Downloads","Desktop","Documents","Models",".cache\\lm-studio\\models"})dirs.Add(Path.Combine(user,n));
  if(installed.Models!=null)foreach(var m in installed.Models)if(m!=null)foreach(string p in new[]{m.BasaltPack,m.Path})if(IsInput(p))return p;
  foreach(var d in dirs)try{
   if(String.IsNullOrEmpty(d)||d.StartsWith(@"\\")||!Directory.Exists(d))continue;
   foreach(var sub in new[]{d}.Concat(Directory.EnumerateDirectories(d).Take(120))){
    try{if((File.GetAttributes(sub)&FileAttributes.ReparsePoint)!=0)continue;foreach(var f in Directory.EnumerateFiles(sub,"*.basalt"))if(IsInput(f))return f;}catch{}
   }
  }catch{}
  return null;
 }
 static bool IsInput(string p){try{return !String.IsNullOrEmpty(p)&&!p.StartsWith(@"\\")&&p.EndsWith(".basalt",StringComparison.OrdinalIgnoreCase)&&new FileInfo(p).Length==Upgrade.Size&&Upgrade.Detect(p).StartsWith("Qwen4");}catch{return false;}}
 void SetSource(string p){source.Text=p;output.Text=Path.Combine(Path.GetDirectoryName(p),Upgrade.Name);RefreshInput();}
 void ShowEnd(TextBox t){t.SelectionStart=t.TextLength;t.ScrollToCaret();}
 void RefreshInput(){
  start.Enabled=false;bar.Value=0;start.Text="Upgrade";clock.Text="The kit will verify the original before writing.";
  if(source.Text=="")return;
  try{
   detected.Text=Upgrade.Detect(source.Text);ShowEnd(source);ShowEnd(output);
   long free=Upgrade.Free(Path.GetDirectoryName(output.Text));long need=Upgrade.Need(output.Text,Upgrade.Final);
   disk.Text=String.Format("{0:F2} GiB needed   /   {1:F2} GiB available   /   Original kept",need/1073741824.0,free/1073741824.0);
   if(new FileInfo(source.Text).Length!=Upgrade.Size){status.Text="Unsupported input. Choose the current stock NVFP4 pack.";return;}
   if(free<need){status.Text="Insufficient space. Change the output folder or free up disk space.";return;}
   if(File.Exists(output.Text))start.Text="Verify existing upgrade";
   else if(File.Exists(output.Text+".swift-part"))start.Text="Resume upgrade";
   start.Enabled=true;status.Text="Ready to verify stock and build your model.";
  }catch(Exception ex){status.Text="Cannot use this location.";disk.Text=ex.Message;}
 }
 void Pick(object sender,EventArgs e){using(var d=new OpenFileDialog{Filter="Basalt pack|*.basalt",Title="Select the original Qwen4 NVFP4 pack"})if(d.ShowDialog(this)==DialogResult.OK)SetSource(d.FileName);}
 void Choose(object sender,EventArgs e){using(var d=new FolderBrowserDialog{Description="Choose a local folder for the new .basalt model"})if(d.ShowDialog(this)==DialogResult.OK){output.Text=Path.Combine(d.SelectedPath,Upgrade.Name);RefreshInput();}}
 static string Time(double sec){return TimeSpan.FromSeconds(Math.Max(0,Math.Min(359999,sec))).ToString(@"hh\:mm\:ss");}
 async void Begin(object s,EventArgs e){
  if(active){engine.Cancel=true;start.Enabled=false;start.Text="Stopping…";return;}
  engine=new Upgrade();active=true;start.Text="Cancel and keep progress";browse.Enabled=choose.Enabled=quality.Enabled=false;
  stock=source.Text;destination=output.Text;
  watch.Restart();long last=-250;
  engine.Progress=(label,n,total)=>{
   long now=watch.ElapsedMilliseconds;
   if(now-last<180)return;last=now;
   BeginInvoke((Action)delegate{if(!active)return;bar.Value=(int)(1000*n/total);
    status.Text=label;
    clock.Text=String.Format("{0:F1}%      Elapsed  {1}      ETA  {2}",n*100.0/total,Time(now/1000.0),now<1800||n==0?"Calculating…":Time(now/1000.0*(total-n)/n));});
  };
  try{
   await Task.Run(()=>engine.Apply(stock,destination));
   active=false;Ready(true);bar.Value=1000;
   status.Text="Verified and ready   /   "+Time(watch.Elapsed.TotalSeconds);
   clock.Text="SHA-256   "+engine.Digest.Substring(0,20)+"…    •    Full checksum in the model folder";
   try{WriteNew(destination+".sha256",engine.Digest+"  "+Path.GetFileName(destination)+"\r\n");WriteNew(ConfigPath(),Config(destination,Context));}
   catch(Exception err){clock.Text="Model saved. Could not save optional files. "+err.Message;}
  }catch(OperationCanceledException){active=false;Ready(false);RefreshInput();status.Text="Stopped safely. Retry to verify and continue.";}
  catch(Exception err){active=false;Ready(false);RefreshInput();status.Text="Upgrade stopped. The original is unchanged.";MessageBox.Show(this,err.Message,"Swift Upgrade Kit",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
  finally{watch.Stop();active=false;start.Enabled=true;}
 }
 int Context {get{return quality.SelectedIndex==1?8192:32768;}}
 string ConfigPath(){return destination+"."+Context+".json";}
 static void WriteNew(string path,string text){
  if(File.Exists(path)){Upgrade.Check(File.ReadAllText(path)==text,"An existing sidecar differs. Move it aside first: "+path);return;}
  string t=path+"."+Guid.NewGuid().ToString("N")+".tmp";
  try{File.WriteAllText(t,text,new UTF8Encoding(false));File.Move(t,path);}finally{if(File.Exists(t))File.Delete(t);}
 }
 void Safe(Action a){try{a();}catch(Exception ex){MessageBox.Show(this,ex.Message,"Swift Upgrade Kit");}}
 string PickExe(string file){
  using(var d=new OpenFileDialog{Title="Choose your installed "+file,Filter=file+"|"+file,FileName=file})return d.ShowDialog(this)==DialogResult.OK?d.FileName:null;
 }
 string BasaltHome(){
  string r=installed.BasaltRoot;
  if(!String.IsNullOrEmpty(r)&&File.Exists(Path.Combine(r,"bin","basalt.exe")))return r;
  string p=PickExe("basalt.exe");if(p==null)return null;
  var folder=Directory.GetParent(Path.GetDirectoryName(p));if(folder==null||!File.Exists(Path.Combine(folder.FullName,"bin","basalt.exe")))throw new IOException("Select bin\\basalt.exe in your existing Basalt 0.12.0 installation.");
  installed.BasaltRoot=folder.FullName;return folder.FullName;
 }
 void OpenLauncher(object sender,EventArgs e){Safe(delegate{
  string local=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
  string exe=new[]{@"Programs\LlamaLauncher\LlamaLauncher.exe",@"LlamaLauncher\LlamaLauncher.exe",@"Programs\llama.cpp Launcher\LlamaLauncher.exe"}.Select(x=>Path.Combine(local,x)).FirstOrDefault(File.Exists)??PickExe("LlamaLauncher.exe");if(exe==null)return;
  string root=BasaltHome();if(root==null)return;
  string text=Profiles(destination,stock,root,Context);
  string d=Path.Combine(local,"SwiftUpgradeKit",Upgrade.Hash(Encoding.UTF8.GetBytes(text)).Substring(0,16));
  Directory.CreateDirectory(d);string file=Path.Combine(d,"settings.json");
  if(!File.Exists(file))WriteNew(file,text);
  Process.Start(new ProcessStartInfo(exe,"--no-import --data-dir \""+d+"\""){WorkingDirectory=Path.GetDirectoryName(exe),UseShellExecute=false});
 });}
 void RunServer(object sender,EventArgs e){Safe(delegate{
  string root=BasaltHome();if(root==null)return;
  WriteNew(ConfigPath(),Config(destination,Context));
  var info=new ProcessStartInfo(Path.Combine(root,"bin","basalt.exe"),"serve --config \""+ConfigPath()+"\""){WorkingDirectory=root,UseShellExecute=false};
  info.EnvironmentVariables["PATH"]=Path.Combine(root,"bin")+";"+info.EnvironmentVariables["PATH"];
  Process.Start(info);clock.Text="Qwen Code    http://127.0.0.1:8080/v1    •    swift-heretic";
 });}
 [STAThread] public static void Main(){Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);Application.Run(new SwiftWindow());}
}
