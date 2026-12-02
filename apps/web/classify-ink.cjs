const ts=require('typescript'), fs=require('fs'), path=require('path');
const targets=new Set(['success','warning','info']);
const files=[];
(function walk(d){for(const f of fs.readdirSync(d)){const p=path.join(d,f);const st=fs.statSync(p);if(st.isDirectory())walk(p);else if(p.endsWith('.tsx'))files.push(p);}})('src');
const iconImports=new Map();
for(const f of files){
  const txt=fs.readFileSync(f,'utf8');
  const icons=new Set();
  for(const m of txt.matchAll(/import\s+(?:type\s+)?\{([^}]+)\}\s+from\s+'(lucide-react|@mui\/icons-material[^']*)'/g)){
    m[1].split(',').forEach(x=>{const n=x.trim().split(/\s+as\s+/).pop().trim(); if(n)icons.add(n);});
  }
  iconImports.set(f,icons);
}
const rows=[];
for(const f of files){
  const txt=fs.readFileSync(f,'utf8');
  const sf=ts.createSourceFile(f,txt,ts.ScriptTarget.Latest,true,ts.ScriptKind.TSX);
  const icons=iconImports.get(f)||new Set();
  function isTargetStr(node){
    return ts.isStringLiteral(node)||ts.isNoSubstitutionTemplateLiteral(node) ? /^(success|warning|info)\.main$/.test(node.text) : (ts.isStringLiteral(node)?targets.has(node.text.split('.')[0]):false);
  }
  function visit(node){
    if(ts.isJsxOpeningElement(node)||ts.isJsxSelfClosingElement(node)){
      const tag=node.tagName.getText(sf);
      for(const a of node.attributes.properties){
        if(!ts.isJsxAttribute(a))continue;
        const an=a.name.getText(sf);
        if(an==='color'&&a.initializer&&ts.isStringLiteral(a.initializer)){
          const v=a.initializer.text;
          if(/^(success|warning|info)\.main$/.test(v)) rows.push({f,line:sf.getLineAndCharacterOfPosition(node.getStart()).line+1,tag,kind:'prop',val:v});
        }
        if(an==='sx'&&a.initializer&&ts.isJsxExpression(a.initializer)&&a.initializer.expression&&ts.isObjectLiteralExpression(a.initializer.expression)){
          for(const pr of a.initializer.expression.properties){
            if(ts.isPropertyAssignment(pr)&&pr.name.getText(sf)==='color'&&ts.isStringLiteral(pr.initializer)){
              const v=pr.initializer.text;
              if(/^(success|warning|info)\.main$/.test(v)) rows.push({f,line:sf.getLineAndCharacterOfPosition(pr.getStart()).line+1,tag,kind:'sx',val:v});
            }
          }
        }
      }
    }
    ts.forEachChild(node,visit);
  }
  visit(sf);
}
const byTag={};
for(const r of rows){byTag[r.tag]=(byTag[r.tag]||0)+1;}
console.log(JSON.stringify({total:rows.length,byTag},null,1));
fs.writeFileSync('/tmp/ink-rows.json',JSON.stringify(rows,null,1));
