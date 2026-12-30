using System;
using System.IO;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Windows.Forms;
class Tests {
 static void Ok(bool b,string t){if(!b)throw new Exception("FAILED "+t);Console.WriteLine("PASS "+t);}
 static void Fail(Action a,string expect){try{a();}catch(Exception ex){if(ex.Message.IndexOf(expect,StringComparison.OrdinalIgnoreCase)>=0){Console.WriteLine("PASS rejection: "+expect);return;}throw;}throw new Exception("Accepted "+expect);}
 [STAThread] static int Main(){
  try{Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException); Run();return 0;}
  catch(Exception e){Console.Error.WriteLine(e);return 1;}
 }
 static void Run(){
  string src=Path.GetFullPath("test stock.basalt"),dst=Path.GetFullPath("test hybrid.basalt"),part=dst+".swift-part";
  var hdr=File.ReadAllBytes("test.hdr");string stock=File.ReadAllText("test.sha"),head;
  using(var f=File.OpenRead(src))head=Upgrade.Hash(Upgrade.Header(f));
  long length=new FileInfo(src).Length;
  var engine=new Upgrade();
  string delta="projections.gz";
  Action apply=()=>engine.Execute(src,dst,length,stock,head,hdr,delta,Kit.Delta,"metadata.gz",Kit.Meta);
  Application.EnableVisualStyles();
  using(var win=new SwiftWindow()){
   win.Show();Application.DoEvents();
   Ok(win.Visible&&win.Controls.OfType<Button>().Any(b=>b.Text=="Upgrade"&&b.Visible),"Windows GUI launch and Upgrade button");
   win.Close();
  }
  File.WriteAllText("wrong.basalt","incorrect input");
  Fail(()=>engine.Apply("wrong.basalt",dst),"Expected");
  engine.Available=d=>0;
  Fail(apply,"Insufficient");
  engine.Available=Upgrade.Free;
  delta="wrong.basalt";Fail(apply,"checksum");delta="projections.gz";
  Ok(!File.Exists(part)&&!File.Exists(dst),"No output on preflight failure");
  using(var f=File.Open(src,FileMode.Open,FileAccess.Write)){f.Position=123456;f.WriteByte(17);}
  Fail(apply,"Stock SHA-256 mismatch");
  using(var f=File.Open(src,FileMode.Open,FileAccess.Write)){f.Position=123456;f.WriteByte(0);}
  engine.Progress=(s,n,total)=>{if(s.StartsWith("Applying")&&n>length+250000000)engine.Cancel=true;};
  try{apply();throw new Exception("Did not cancel");}catch(OperationCanceledException){}
  Ok(File.Exists(part)&&!File.Exists(dst),"Cancel leaves a resumable partial");
  int original;
  using(var f=File.Open(part,FileMode.Open,FileAccess.ReadWrite)){f.Position=75000;original=f.ReadByte();f.Position--;f.WriteByte((byte)(original^1));}
  engine=new Upgrade();Fail(apply,"differs at byte");
  using(var f=File.Open(part,FileMode.Open,FileAccess.Write)){f.Position=75000;f.WriteByte((byte)original);}
  bool resumed=false;engine.Progress=(s,n,total)=>{if(s.StartsWith("Checking saved"))resumed=true;};
  apply();
  Ok(resumed&&!File.Exists(part)&&File.Exists(dst)&&Upgrade.DiskHash(dst)==engine.Digest,"Resume through end, real 1.42 GB target section, atomic move, paths with spaces");
  string final=engine.Digest;
  engine=new Upgrade();apply();Ok(engine.Digest==final,"Reopen existing output without replacement");
  File.WriteAllText("checked.json",SwiftWindow.Config(Path.GetFullPath(Upgrade.Name),32768));
  File.WriteAllText("compact.json",SwiftWindow.Config(Path.GetFullPath(Upgrade.Name),8192));
  File.WriteAllText("profiles.json",SwiftWindow.Profiles(dst,src,@"C:\Basalt",32768));
  File.Delete(dst);Ok(Upgrade.DiskHash(src)==stock,"Rollback leaves fixture stock identical");
 }
}
