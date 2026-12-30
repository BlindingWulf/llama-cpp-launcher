using System;
using System.IO;
using System.IO.Compression;
using System.Text;
using System.Diagnostics;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Runtime.InteropServices;

public sealed class Upgrade {
 public const string Stock="09bc931b1a7b8e2544fcc2b9d8c567f72e778fd4b4cbad0d7c21f7a74e3d07c0";
 public const string Name="Qwen4-Swift-Heretic-NVFP4.basalt";
 public const long Size=34384266513L, Final=34384266927L;
 public const string HeaderHash="5fca0fee936e60b378676462dd3b546db3ee25de70758bad7750e40f1ac6635e";
 public const string SourceHeader="648aacc446137f0c2ecb1319d69903048387f65cade09a0895d37f4b50cea92d";
 public static string Root=AppDomain.CurrentDomain.BaseDirectory;
 public static string Payload(string n){return Path.Combine(Root,n);}
 public static string Hex(byte[] b){return BitConverter.ToString(b).Replace("-","").ToLowerInvariant();}
 public static string Hash(byte[] b){using(var h=new SHA256CryptoServiceProvider())return Hex(h.ComputeHash(b));}
 public static string DiskHash(string s){using(var f=File.OpenRead(s))using(var h=new SHA256CryptoServiceProvider())return Hex(h.ComputeHash(f));}
 public static void Check(bool v,string m){if(!v)throw new InvalidDataException(m);}
 public static void Read(Stream f,byte[] b,int n){for(int k=0;k<n;){int r=f.Read(b,k,n-k); if(r==0)throw new EndOfStreamException("Unexpected end of "+f.ToString()); k+=r;}}
 public static byte[] Header(Stream f){var b=new byte[65536];f.Position=0;Read(f,b,b.Length);return b;}
 public static string Version(long size){
  if(size==34384266479L)return "Earlier NVFP4 size (before the IQ4_NL update).";
  if(size==46176601478L||size==45373384493L||size==45373376162L)return "Size matches a legacy Qwen4 release.";
  return size<Size?"File is short by "+(Size-size).ToString("N0")+" bytes.":"Wrong file size.";
 }
 public static string Detect(string path){
  using(var f=File.OpenRead(path)){
   if(f.Length<65536)return "Incomplete or invalid pack. Expected 34,384,266,513 bytes.";
   var h=Header(f);
   if(Encoding.ASCII.GetString(h,0,8)!="BASALTMF")return "Missing BASALTMF signature. Choose a Basalt pack.";
   if(Hash(h)==HeaderHash)return "Hybrid output selected. Choose the original stock pack.";
   if(f.Length!=Size)return Version(f.Length)+" Expected 34,384,266,513 bytes. Got "+f.Length.ToString("N0")+".";
   if(Hash(h)!=SourceHeader)return "Unrecognized v"+BitConverter.ToUInt32(h,8)+" table. Full SHA-256 will identify this revision.";
   return "Qwen4-35B-A3B   /   NVFP4   /   Basalt v2   /   20 sections";
  }
 }
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
 static extern bool GetDiskFreeSpaceEx(string dir,out long free,out long all,out long remaining);
 public static long Free(string dir){long a,b,c;if(!GetDiskFreeSpaceEx(dir,out a,out b,out c))throw new IOException("Cannot check free space in "+dir);return a;}
 public static long Need(string dest,long size){
   string tmp=dest+".swift-part";
   return (File.Exists(dest)?0:Math.Max(0,size-(File.Exists(tmp)?new FileInfo(tmp).Length:0)))+16777216;
 }
 public class Part {public string Name,Sum; public long Off,Len;}
 public static List<Part> Parts(byte[] h) {
  var list=new List<Part>();long last=65536;
  Check(Encoding.ASCII.GetString(h,0,8)=="BASALTMF"&&BitConverter.ToInt32(h,8)==2,"Not a single-file Basalt v2 header.");
  int count=BitConverter.ToInt32(h,12);Check(count>=1&&count<=511,"Invalid section count.");
  for(int k=0;k<count;k++){
   int j=64+128*k;var p=new Part{Name=Encoding.ASCII.GetString(h,j,64).TrimEnd('\0'),Off=BitConverter.ToInt64(h,j+64),Len=BitConverter.ToInt64(h,j+72),Sum=Hex(new ArraySegment<byte>(h,j+80,32).ToArrayCompat())};
   Check(p.Off>=last&&p.Off%2097152==0&&p.Len>0,"Invalid offsets for "+p.Name);
   last=checked(p.Off+p.Len);list.Add(p);
  }
  Check(last==BitConverter.ToInt64(h,16),"Incorrect pack length.");return list;
 }
 public volatile bool Cancel;
 public Action<string,long,long> Progress=delegate{};
 public Func<string,long> Available=Free;
 public string Digest;
 public long Done,Total;
 void Step(string stage,int n){
  Done+=n;Progress(stage,Done,Total);if(Cancel)throw new OperationCanceledException();
 }
 static void Feed(HashAlgorithm h,byte[] buf,int n){h.TransformBlock(buf,0,n,null,0);}
 static string Finish(HashAlgorithm h){h.TransformFinalBlock(new byte[0],0,0);return Hex(h.Hash);}
 const int Block=2*1024*1024;
 readonly byte[] buf=new byte[Block],extra=new byte[Block],prior=new byte[Block];
 string Sum(Stream f,string stage){
  f.Position=0;
  using(var s=new SHA256CryptoServiceProvider()){int n;while((n=f.Read(buf,0,Block))>0){Feed(s,buf,n);Step(stage,n);}return Finish(s);}
 }
 public void Apply(string source,string dest){
  var h=File.ReadAllBytes(Payload("hybrid.hdr"));
  Check(Hash(h)==HeaderHash,"The kit header is damaged. Extract the verified ZIP again.");
  Execute(source,dest,Size,Stock,SourceHeader,h,Payload("projections.gz"),Kit.Delta,Payload("metadata.gz"),Kit.Meta);
 }
 public void Execute(string source,string dest,long size,string stock,string sourceHead,byte[] h,string patch,string patchHash,string meta,string metaHash){
  var sections=Parts(h);long length=BitConverter.ToInt64(h,16);
  string tmp=dest+".swift-part",dir=Path.GetDirectoryName(dest);
  Check(!String.Equals(Path.GetFullPath(source),Path.GetFullPath(dest),StringComparison.OrdinalIgnoreCase),"Input and output must differ.");
  var need=Need(dest,length);
  Check(Available(dir)>=need,"Insufficient space. Need "+(need/1073741824.0).ToString("F2")+" GiB free on the output drive. Stock stays untouched.");
  using(var input=new FileStream(source,FileMode.Open,FileAccess.Read,FileShare.Read,131072,FileOptions.SequentialScan))
  using(var delta=File.OpenRead(patch))
  using(var metadata=File.OpenRead(meta)){
   Check(input.Length==size,Version(input.Length)+" Expected "+size+" bytes, found "+input.Length+".");
   bool existing=File.Exists(dest);
   Total=size+delta.Length+metadata.Length+2*length;
   Done=0;
   Check(Sum(delta,"Checking projection patch")==patchHash&&Sum(metadata,"Checking metadata")==metaHash,"Patch checksum mismatch. Re-extract the ZIP.");
   var result=Sum(input,"Checking stock SHA-256");
   if(result=="82d6bdee6ec49ecf56ba38c55265d698d0954070ca8089c368820c14bfdd9371")throw new InvalidDataException("Stock revision ff5ac569ee predates the December 7 MTP update. This kit supports the newer 09bc931b pack only.");
   Check(result==stock,"Stock SHA-256 mismatch. Expected "+stock+", got "+result+". This file is incomplete, modified or a different revision.");
   var sh=Header(input);
   Check(Hash(sh)==sourceHead,"Stock section table mismatch.");
   var orig=Parts(sh);
   Check(orig.Count==sections.Count,"Section count mismatch.");
   for(int j=0;j<orig.Count;j++){
    Part a=orig[j],b=sections[j];
    Check(a.Name==b.Name&&a.Off==b.Off&&(a.Name=="meta"||a.Len==b.Len)&&(a.Name=="meta"||a.Name=="dense_i8"||a.Sum==b.Sum),"Incompatible section "+a.Name);
   }
   delta.Position=metadata.Position=0;
   bool resume=File.Exists(tmp);
   string path=existing?dest:tmp;
   if(resume||existing)Check((File.GetAttributes(path)&FileAttributes.ReparsePoint)==0,"Output links are unsupported.");
   using(var output=new FileStream(path,existing||resume?FileMode.Open:FileMode.CreateNew,existing?FileAccess.Read:FileAccess.ReadWrite,FileShare.None,131072,FileOptions.SequentialScan))
   using(var zip=new GZipStream(delta,CompressionMode.Decompress))
   using(var mz=new GZipStream(metadata,CompressionMode.Decompress))
   using(var expected=new SHA256CryptoServiceProvider()){
    long saved=output.Length;
    Check(!(resume&&!existing&&saved<65536),"Unrecognized partial file. Move the .swift-part file aside, then retry.");
    Check(saved<=length&&(!existing||saved==length),"Conflicting output length. Move the conflicting file aside.");
    long pos=0;
    Action<byte[],int,string> emit=(data,n,label)=>{
     int overlap=(int)Math.Max(0,Math.Min((long)n,saved-pos));
     if(overlap>0){
      Read(output,prior,overlap);
      for(int k=0;k<overlap;k++)if(prior[k]!=data[k])throw new InvalidDataException("Existing "+(existing?"model":"partial file")+" differs at byte "+(pos+k)+". Move it aside before retrying. No files were replaced.");
     }
     if(n>overlap){Check(!existing,"Existing output is incomplete.");output.Write(data,overlap,n-overlap);}
     Feed(expected,data,n);pos+=n;Step(overlap>0?"Checking saved data":label,n);
    };
    emit(h,h.Length,"Writing new section table");
    foreach(Part p in sections){
     while(pos<p.Off){int n=(int)Math.Min(Block,p.Off-pos);Array.Clear(buf,0,n);emit(buf,n,"Aligning sections");}
     input.Position=p.Off;
     using(var hash=new SHA256CryptoServiceProvider()){
      for(long left=p.Len;left>0;){
       int n=(int)Math.Min(Block,left);
       if(p.Name=="meta")Read(mz,buf,n);
       else{
        Read(input,buf,n);
        if(p.Name=="dense_i8"){Read(zip,extra,n);for(int k=0;k<n;k++)buf[k]=unchecked((byte)(buf[k]+extra[k]));}
       }
       Feed(hash,buf,n);emit(buf,n,p.Name=="dense_i8"?"Applying Swift + Heretic projections":"Building  /  "+p.Name);
       left-=n;
      }
      Check(Finish(hash)==p.Sum,"Section SHA-256 mismatch in "+p.Name+". No model finalized.");
     }
    }
    Check(zip.ReadByte()==-1&&mz.ReadByte()==-1&&pos==length&&output.Length==length,"Patch or output length mismatch.");
    if(!existing)output.Flush(true);
    Digest=Finish(expected);
    Check(Sum(output,"Verifying complete model")==Digest,"Disk readback failed. Do not use the partial file.");
   }
   if(Cancel)throw new OperationCanceledException();
   if(!existing)File.Move(tmp,dest);
  }
 }
}
static class Segments { public static byte[] ToArrayCompat(this ArraySegment<byte> seg){byte[] b=new byte[seg.Count];Buffer.BlockCopy(seg.Array,seg.Offset,b,0,b.Length);return b;} }
