// Stable synthetic fixtures for native tests, independent of the local review snapshot.
const sampleRepos=[
 ['atlas-api','Java',['order-core','order-contract','payment-ledger']],
 ['atlas-console','Web'],['atlas-worker','Go'],['audio-engine','C'],['billing-service','Java',['invoice-model','tax-engine']],
 ['catalog-api','Java'],['checkout-ui','Web'],['cloud-agent','Go'],['cloud-console','Web'],
 ['data-export','Python'],['design-system','Web'],['desktop-shell','Rust'],['docs','文档'],['edge-proxy','Go'],
 ['event-consumer','Java'],['gateway','Go'],['identity-service','Java'],['image-codec','C'],
 ['inventory','Java'],['mail-worker','Go'],['mobile-sdk','Java'],['observability','Helm'],['order-sync','Go'],
 ['pricing','Java'],['release-tools','Rust'],['search-api','Java'],['status-page','Web'],['storage','Rust']
];
const sampleTasks=[
 ['订单导出','export-orders',0,1,2,'导出接口','筛选面板','异步队列'],
 ['支付对账','reconcile',4,0,14,'账单核对','差额校验','重试事件'],
 ['登录保护','sign-in',16,1,15,'登录限流','验证码','会话续期'],
 ['音频降噪','denoise',3,11,20,'滤波算法','音量面板','采集适配'],
 ['库存预警','stock-alerts',18,19,8,'阈值计算','邮件提醒','规则配置'],
 ['结果排序','ranking',25,5,6,'相关度评分','索引更新','排序控件'],
 ['图片压缩','compress',17,27,2,'编码参数','对象归档','批处理'],
 ['离线模式','offline',7,11,12,'缓存策略','状态展示','使用指南'],
 ['流量控制','throttle',13,15,21,'连接上限','请求配额','监控指标'],
 ['调价计划','pricing',23,6,0,'生效时间','价格预览','订单快照'],
 ['订单追踪','tracking',22,0,1,'物流同步','状态查询','时间线'],
 ['主题适配','contrast',10,8,26,'深色模式','图表配色','对比度'],
 ['报表订阅','subscribe',9,19,4,'定时生成','订阅通知','账期设置'],
 ['版本发布','release',24,12,20,'构建校验','更新日志','兼容检查'],
 ['分片上传','upload',27,15,8,'断点恢复','分片签名','上传进度'],
 ['发票重开','invoice',4,1,14,'冲销流程','表单校验','结果回调'],
 ['退款审批','refund',0,6,19,'审批规则','申请页面','审批通知'],
 ['多语言支持','locales',10,11,12,'语言包','语言切换','术语表'],
 ['搜索提示','suggest',25,5,1,'热词召回','词库同步','联想输入'],
 ['离线回放','playback',3,7,20,'声道合并','断流恢复','播放事件'],
 ['访问日志','access-log',13,21,9,'采样配置','请求计数','审计导出'],
 ['数据归档','archive',27,2,24,'冷热分层','归档队列','恢复命令'],
 ['批量调价','bulk-price',23,8,5,'阶梯定价','导入预览','缓存失效'],
 ['账号迁移','migration',16,20,12,'身份映射','凭证更新','迁移说明'],
 ['订单校验','validate',0,18,22,'重复提交','库存锁定','幂等回放'],
 ['服务巡检','health',7,26,21,'探针采集','状态摘要','告警分组'],
 ['折扣叠加','discount',23,6,4,'优惠规则','优惠展示','退差处理'],
 ['批量通知','notify',19,14,8,'投递队列','消息去重','模板预览'],
 ['会话管理','sessions',16,15,1,'设备列表','令牌刷新','退出登录'],
 ['增量索引','reindex',25,2,5,'索引切换','增量消费','字段映射'],
 ['数据清理','cleanup',9,27,24,'过期检查','分批删除','预演输出'],
 ['音频转码','transcode',3,20,11,'采样精度','格式协商','设备选择'],
 ['边缘缓存','edge-cache',13,7,17,'缓存预热','拉取重试','缩略图'],
 ['无障碍优化','a11y',10,26,6,'键盘焦点','读屏文本','表单导航'],
 ['容灾演练','failover',21,15,12,'探针切换','流量回切','恢复手册'],
 ['历史订单','history',0,22,1,'归档查询','订单补录','历史列表']
];
const sampleClock=Date.parse('2026-12-26T01:29:09+08:00')/1000;
const seenRepos=new Set();
const source=sampleTasks.flatMap(([taskName,task,...fields],group)=>fields.slice(0,3).map((index,i)=>{
 const id=group*3+i,[repo,rootType,modules=[]]=sampleRepos[index],feature=fields[3+i];
 const main=!seenRepos.has(repo)&&group>=6; if(main)seenRepos.add(repo);
 const root=main?2:group%2,leaf=main?repo:repo+'-'+task;
 const path=['~/Worktrees/','~/Sandbox/','~/Projects/'][root]+leaf;
 const detached=!main&&(group===8||id%11===7),iteration=['2033.2.1.0','2033.2.0.0','2033.1.4.0'][Math.floor(group/4)%3];
 const branch=main?'main':detached?'HEAD':(id%4===0?iteration+'/':'')+'feat/'+task;
 const sha=Array.from({length:5},(_,n)=>((Math.imul(id+7+n*83,0x9e3779b1)^Math.imul(16565+id*id,13+n*997))>>>0).toString(16).padStart(8,'0')).join('');
 const time=sampleClock-1800-group*group*2900-i*419;
 const birth=id===7?sampleClock-1200:time-1200-(id%6)*41291;
 const purpose=id===0?'按下单时间和状态导出订单，支持大批量数据分批下载。':'为「'+taskName+'」实现'+feature+'，验证改动在当前版本中的表现。';
 const label=(group>6&&id%5===1)?null:{version:1,name:taskName+' · '+feature,purpose,features:[taskName,feature],taskId:task,ref:detached?sha:'refs/heads/'+branch,...(id%5===4?{}:{iteration})};
 return {id,repo,rootType,modules,path,leaf,branch,sha,time:id===7?sampleClock-15*86400:time,birth,main,task,taskName,label,root}
}));
console.log(JSON.stringify(source));
