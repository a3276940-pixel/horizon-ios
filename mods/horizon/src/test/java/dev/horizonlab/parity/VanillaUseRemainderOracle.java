package dev.horizonlab.parity;
import com.google.gson.*;import java.io.*;import java.lang.reflect.*;import java.nio.file.*;import java.util.*;
import net.minecraft.core.component.*;import net.minecraft.world.item.*;
/** Native template construction, patch precedence, validation and rollback.
 * 1.21.5 DataComponentPatch stores removals as Optional.empty(); there is no 26.3
 * Removed sentinel class, so patch text renders both as "none". */
public final class VanillaUseRemainderOracle {
 static DataComponentType<Integer>[] keys;
 static Item[] items;static Field components,count,patchMap;
 static Field field(Class<?> c,String n)throws Exception{var f=c.getDeclaredField(n);f.setAccessible(true);return f;}
 static final class ItemStackTemplate {
  private final net.minecraft.core.Holder<Item> item;private final int count;private final DataComponentPatch components;
  ItemStackTemplate(net.minecraft.core.Holder<Item> item,int count,DataComponentPatch components){if(count==0||item.value()==Items.AIR)throw new IllegalStateException("Item must be non-empty");this.item=item;this.count=count;this.components=components;}
  static ItemStackTemplate fromStack(ItemStack stack){return new ItemStackTemplate(stack.getItemHolder(),stack.getCount(),stack.getComponentsPatch());}
  static ItemStackTemplate fromNonEmptyStack(ItemStack stack){if(stack.isEmpty())throw new IllegalStateException("Stack must be non-empty");return fromStack(stack);}
  static ItemStackTemplate fromNonEmptyStack(ItemStack stack,int count){if(stack.isEmpty()||count<=0)throw new IllegalStateException("Stack must be non-empty");return new ItemStackTemplate(stack.getItemHolder(),count,stack.getComponentsPatch());}
  ItemStackTemplate withCount(int count){if(count==this.count)return this;return new ItemStackTemplate(item,count,components);}
  net.minecraft.core.Holder<Item> item(){return item;}
  int count(){return count;}
  DataComponentPatch components(){return components;}
  <T>T get(DataComponentType<? extends T> type){return new ItemStack(item,count,components).get(type);}
  private ItemStack validate(ItemStack stack){var error=ItemStack.validateStrict(stack).error();if(error.isPresent())return ItemStack.EMPTY;return stack;}
  ItemStack create(){return validate(new ItemStack(item,count,components));}
  ItemStack apply(DataComponentPatch patch){return apply(count,patch);}
  ItemStack apply(int count,DataComponentPatch patch){var stack=new ItemStack(item,count,patch);stack.applyComponents(components);return validate(stack);}
 }
 static String opt(Object o){if(o instanceof Optional<?> optional)o=optional.orElse(null);return o==null?"none":o.toString();}
 static int kind(Item i){for(int k=0;k<items.length;k++)if(items[k]==i)return k;throw new AssertionError();}
 static int key(Object k){for(int i=0;i<keys.length;i++)if(keys[i]==k)return i;throw new AssertionError();}
 static DataComponentMap prototype(JsonArray a){var b=DataComponentMap.builder();for(var e:a){var p=e.getAsJsonArray();b.set(keys[p.get(0).getAsInt()],p.get(1).getAsInt());}return b.build();}
 static DataComponentPatch patch(JsonArray a){var b=DataComponentPatch.builder();for(var e:a){var p=e.getAsJsonArray();if(p.get(1).isJsonNull())b.remove(keys[p.get(0).getAsInt()]);else b.set(keys[p.get(0).getAsInt()],p.get(1).getAsInt());}return b.build();}
 static String patchText(DataComponentPatch p)throws Exception{var j=new StringJoiner(",");for(var e:((Map<?,?>)patchMap.get(p)).entrySet())j.add(key(e.getKey())+"="+opt(e.getValue()));return j.toString();}
 static void all(PrintWriter out,ItemStack[] stacks,ItemStackTemplate[] templates)throws Exception{
  for(int i=0;i<3;i++){var s=stacks[i];var v=new StringJoiner(",");for(var k:keys)v.add(opt(s.get(k)));out.println("stack "+i+" "+(s==ItemStack.EMPTY)+" "+kind(s.getItem())+" "+count.getInt(s)+" "+s.getCount()+" "+s.getPopTime()+" "+s.isEmpty()+" "+ItemStack.validateStrict(s).isSuccess()+" | "+v+" | "+patchText(((PatchedDataComponentMap)components.get(s)).asPatch()));}
  for(int i=0;i<3;i++){var t=templates[i];if(t==null){out.println("template "+i+" none");continue;}var v=new StringJoiner(",");for(var k:keys)v.add(opt(t.get(k)));out.println("template "+i+" "+kind(t.item().value())+" "+t.count()+" | "+v+" | "+patchText(t.components()));}
  for(int a=0;a<3;a++)for(int b=a+1;b<3;b++)out.println("same "+a+" "+b+" "+(stacks[a]==stacks[b])+" "+(templates[a]==templates[b]));
 }
 public static void main(String[] args)throws Exception{
  net.minecraft.SharedConstants.tryDetectVersion();net.minecraft.server.Bootstrap.bootStrap();keys=new DataComponentType[]{DataComponents.MAX_STACK_SIZE,DataComponents.MAX_DAMAGE,DataComponents.DAMAGE};items=new Item[]{Items.AIR,Items.STICK,Items.SHIELD};components=field(ItemStack.class,"components");count=field(ItemStack.class,"count");patchMap=field(DataComponentPatch.class,"map");
  Path dir=Path.of(args[1]);try(var out=new PrintWriter(Files.newBufferedWriter(dir.resolve(args[0]+".txt")));var lines=Files.lines(dir.resolve("inputs.txt"))){for(var line:(Iterable<String>)lines::iterator){var f=JsonParser.parseString(line).getAsJsonObject();for(int i=0;i<3;i++)Compat1215.setItemComponents(items[i],prototype(f.getAsJsonArray("prototypes").get(i).getAsJsonArray()));ItemStack.EMPTY.setCount(0);ItemStack.EMPTY.setPopTime(0);((PatchedDataComponentMap)components.get(ItemStack.EMPTY)).clearPatch();var stacks=new ItemStack[3];var templates=new ItemStackTemplate[3];for(int i=0;i<3;i++){var v=f.getAsJsonArray("stacks").get(i).getAsJsonObject();int id=v.get("item").getAsInt();stacks[i]=id<0?ItemStack.EMPTY:new ItemStack(items[id],v.get("count").getAsInt());if(id>=0){stacks[i].setPopTime(5);((PatchedDataComponentMap)components.get(stacks[i])).restorePatch(patch(v.getAsJsonArray("patch")));}}all(out,stacks,templates);
   for(var ov:f.getAsJsonArray("ops")){var op=ov.getAsJsonObject();int a=op.get("a").getAsInt(),b=op.get("b").getAsInt(),n=op.get("count").getAsInt();try{switch(op.get("kind").getAsString()){
    case "convert":{var t=Objects.requireNonNull(templates[op.get("template").getAsInt()]);stacks[b]=new net.minecraft.world.item.component.UseRemainder(t.create()).convertIntoRemainder(stacks[a],n,op.get("infinite").getAsBoolean(),extra->{out.println("extra "+(extra==ItemStack.EMPTY)+" "+kind(extra.getItem())+" "+extra.getCount());if(op.get("fail").getAsInt()==1)throw new IllegalStateException();extra.setCount(op.get("extra_count").getAsInt());stacks[a].setCount(op.get("source_count").getAsInt());int replace=op.get("replace").getAsInt();if(replace>=0)stacks[a]=stacks[replace];stacks[2]=extra;if(op.get("fail").getAsInt()==2)throw new IllegalStateException();});break;}
    case "new":templates[b]=new ItemStackTemplate(items[op.get("item").getAsInt()].builtInRegistryHolder(),n,patch(op.getAsJsonArray("patch")));break;
    case "from":templates[b]=ItemStackTemplate.fromStack(stacks[a]);break;
    case "from-nonempty":templates[b]=ItemStackTemplate.fromNonEmptyStack(stacks[a]);break;
    case "from-count":templates[b]=ItemStackTemplate.fromNonEmptyStack(stacks[a],n);break;
    case "with":templates[b]=templates[a].withCount(n);break;
    case "create":stacks[b]=templates[a].create();break;
    case "apply":stacks[b]=templates[a].apply(patch(op.getAsJsonArray("patch")));break;
    case "apply-count":stacks[b]=templates[a].apply(n,patch(op.getAsJsonArray("patch")));break;
    case "validate-patch":stacks[a].applyComponentsAndValidate(patch(op.getAsJsonArray("patch")));break;
    case "count":stacks[a].setCount(n);break;
    case "prototype":Compat1215.setItemComponents(items[op.get("item").getAsInt()],prototype(op.getAsJsonArray("prototype")));break;
    default:throw new AssertionError();}out.println("result ok");}catch(IllegalStateException|NullPointerException e){out.println("result error");}all(out,stacks,templates);
   }
  }}
 }
}
