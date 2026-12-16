struct Cell { sample_value:f32, opacity:f32, white:f32, width:u32 }
@group(0) @binding(0) var<storage, read> input_data:array<Cell>;
@group(0) @binding(1) var<storage, read_write> result:array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
 let i=id.x;
 if(i>=arrayLength(&input_data)){return;}
 let c=input_data[i];
 if(c.opacity==0.){result[i]=c.sample_value;return;}
 if(c.opacity>0. && c.opacity<0.89){
 result[i]=clamp(round((c.sample_value-c.opacity*c.white)/(1.-c.opacity)),0.,255.);return;
 }
 let size=vec2<i32>(i32(c.width),i32(arrayLength(&input_data)/c.width));
 let p=vec2<i32>(i32(i%c.width),i32(i/c.width));
 var sum=0.;var weight=0.;
 for(var y=-1;y<=1;y++){for(var x=-1;x<=1;x++){
 if(x==0 && y==0){continue;}
 for(var d=1;d<=512;d++){
 let q=p+vec2<i32>(x,y)*d;
 if(any(q<vec2<i32>(0))||any(q>=size)){break;}
 let next=input_data[q.y*size.x+q.x];
 if(next.opacity==0.){
 let f=1./f32(d*d*(x*x+y*y));sum+=next.sample_value*f;weight+=f;break;
 }
 }
 }}
 result[i]=select(c.sample_value,round(sum/max(weight,0.0000001)),weight>0.);
}
