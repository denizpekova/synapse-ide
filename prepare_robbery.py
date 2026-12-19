from pathlib import Path
import hashlib, json

target = Path(r'C:\fivem-rp\txData\Qbox_1D034C.base\resources\[lua-tracks]\[fx-scripts]\[robbery-script]\fx_robbery')
stage = Path('robbery-review')
files = ['server/settings.lua', 'server/main.lua', 'server/heists.lua', 'server/fence.lua', 'server/house.lua', 'server/store.lua', 'server/atm.lua', 'server/chopshop.lua', 'client/fence.lua']
original = {f: (target / f).read_bytes() for f in files}
data = {f: b.decode('utf-8').replace('\r\n', '\n') for f, b in original.items()}

def rep(f, old, new, count=1):
    assert data[f].count(old) == count, (f, old, data[f].count(old))
    data[f] = data[f].replace(old, new)

def section(f, start, end, old, new, count=1):
    a = data[f].index(start)
    b = data[f].index(end, a)
    part = data[f][a:b]
    assert part.count(old) == count, (f, start, old)
    data[f] = data[f][:a] + part.replace(old, new) + data[f][b:]

rep('server/settings.lua', "return IsPlayerAceAllowed(tostring(src), 'admin') or IsPlayerAceAllowed(tostring(src), 'god')", "return IsPlayerAceAllowed(tostring(src), 'god')")
f = 'server/main.lua'
rep(f, 'FXRobbery.getPlayerName = function(player)', '''FXRobbery.getRobberyCfg = function(rType, leaderCid)
    local entry = leaderCid and byCitizen[leaderCid]
    if entry and entry.type == rType and entry.cfgSnapshot then
        return entry.cfgSnapshot
    end
    return FXRobbery.settings.robberies[rType]
end

FXRobbery.getHeistCfg = function(rType, leaderCid)
    local entry = leaderCid and byCitizen[leaderCid]
    if entry and entry.type == rType and entry.hCfgSnapshot then
        return entry.hCfgSnapshot
    end
    if rType == 'jewelry' then
        return FXRobbery.settings.jewelryRobbery
    elseif rType == 'artifact' then
        return FXRobbery.settings.artifactRobbery
    end
    return nil
end

FXRobbery.getLeaderCidBySrc = function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player or not player.PlayerData then return nil end
    return FXRobbery.getLeaderCid(player.PlayerData.citizenid)
end

FXRobbery.getQueueCfg = function(entry)
    return entry and entry.queueSnapshot or FXRobbery.settings.queue
end

FXRobbery.getEntryItemName = function(entry, slotKey)
    local items = entry and entry.itemsSnapshot or FXRobbery.settings.items
    return items[slotKey] or slotKey
end

FXRobbery.getPlayerName = function(player)''')
for old,new in [
('shouldRefund and FXRobbery.settings.queue.refundOnCancel','shouldRefund and FXRobbery.getQueueCfg(entry).refundOnCancel'),
('FXRobbery.settings.queue.offlineGraceSeconds','FXRobbery.getQueueCfg(entry).offlineGraceSeconds'),
('FXRobbery.sendNpcPhoneMessage(src, cid, cfg.label)','FXRobbery.sendNpcPhoneMessage(src, cid, (entry.cfgSnapshot and entry.cfgSnapshot.label) or cfg.label)'),
('FXRobbery.settings.queue.claimTimeoutSeconds','FXRobbery.getQueueCfg(entry).claimTimeoutSeconds'),
('local cfg = FXRobbery.settings.robberies[my.type]','local cfg = my.cfgSnapshot or FXRobbery.settings.robberies[my.type]'),
("entry.keyItem or FXRobbery.getItemName('key')", "entry.keyItem or FXRobbery.getEntryItemName(entry, 'key')"),
('FXRobbery.settings.queue.cancelCooldownSeconds','FXRobbery.getQueueCfg(entry).cancelCooldownSeconds'),
('local cfg = FXRobbery.settings.robberies[entry.type]','local cfg = entry.cfgSnapshot or FXRobbery.settings.robberies[entry.type]\n    local qCfg = FXRobbery.getQueueCfg(entry)'),
('FXRobbery.settings.queue.claimedTimeoutSeconds','qCfg.claimedTimeoutSeconds'),
('FXRobbery.settings.queue.activeTimeoutSeconds','qCfg.activeTimeoutSeconds'),
("local hCfg = entry.type == 'jewelry' and FXRobbery.settings.jewelryRobbery or FXRobbery.settings.artifactRobbery",'local hCfg = FXRobbery.getHeistCfg(entry.type, cid)'),
('FXRobbery.settings.queue.consumeKeyOnStart','FXRobbery.getQueueCfg(entry).consumeKeyOnStart'),
("entry.keyItem or (cfg.requireRedCard and FXRobbery.getItemName('redCard') or FXRobbery.getItemName('key'))", "entry.keyItem or FXRobbery.getEntryItemName(entry, cfg.requireRedCard and 'redCard' or 'key')"),
('local rCfg = FXRobbery.settings.robberies[byCitizen[lCid].type]','local rCfg = byCitizen[lCid].cfgSnapshot or FXRobbery.settings.robberies[byCitizen[lCid].type]')]:
    rep(f,old,new,2 if old in ['FXRobbery.settings.queue.offlineGraceSeconds',"entry.keyItem or FXRobbery.getItemName('key')", "entry.keyItem or (cfg.requireRedCard and FXRobbery.getItemName('redCard') or FXRobbery.getItemName('key'))"] else 1)
rep(f, '        createdAt = os.time(),\n    }', '''        createdAt = os.time(),
        cfgSnapshot = FXRobbery.deepCopy(cfg),
        queueSnapshot = FXRobbery.deepCopy(FXRobbery.settings.queue),
        itemsSnapshot = FXRobbery.deepCopy(FXRobbery.settings.items),
        hCfgSnapshot = (rType == 'jewelry' or rType == 'artifact')
            and FXRobbery.deepCopy(rType == 'jewelry' and FXRobbery.settings.jewelryRobbery or FXRobbery.settings.artifactRobbery)
            or nil,
    }''')
for start,end in [('FXRobbery.canStart =','FXRobbery.startContract ='),('FXRobbery.startContract =','FXRobbery.getEntry =')]:
    section(f,start,end,'local cfg = FXRobbery.settings.robberies[rType]','local cfg = entry.cfgSnapshot or FXRobbery.settings.robberies[rType]')
a=data[f].index('FXRobbery.grantProgressionLoot =')
b=data[f].index('FXRobbery.completeContract =',a)
data[f]=data[f][:a]+'''FXRobbery.grantProgressionLoot = function(src, rType)
    local player = FXRobbery.getPlayerBySrc(src)
    local leaderCid = player and player.PlayerData and FXRobbery.getLeaderCid(player.PlayerData.citizenid) or nil
    local entry = leaderCid and byCitizen[leaderCid] or nil
    if entry and entry.type ~= rType then entry = nil end
    local cfg = FXRobbery.getRobberyCfg(rType, leaderCid)
    if not cfg or not cfg.rewardItem then return end
    local minA = math.max(0, math.floor(tonumber(cfg.rewardItemMin) or 0))
    local maxA = math.max(minA, math.floor(tonumber(cfg.rewardItemMax) or minA))
    if maxA <= 0 then return end
    local amount = math.random(minA, maxA)
    if amount > 0 then
        local itemName = FXRobbery.getEntryItemName(entry, cfg.rewardItem)
        exports.ox_inventory:AddItem(src, itemName, amount)
    end
end

'''+data[f][b:]
f='server/heists.lua'
rep(f,'local rCfg = FXRobbery.settings.robberies[sess.type] or {}','local rCfg = sess.rCfgSnapshot or FXRobbery.getRobberyCfg(sess.type, leaderCid) or {}')
section(f,"lib.callback.register('fxrob:server:heistStart'","lib.callback.register('fxrob:server:heistLootSpot'",'local hCfg = FXRobHeistServer.getConfig(rType)','local preLeaderCid = FXRobbery.getLeaderCidBySrc(src)\n    if not preLeaderCid then return false, \'Oyuncu bulunamadı.\' end\n    local hCfg = FXRobbery.getHeistCfg(rType, preLeaderCid)')
section(f,"lib.callback.register('fxrob:server:heistStart'","lib.callback.register('fxrob:server:heistLootSpot'",'local player = FXRobbery.getPlayerBySrc(src)\n    local leaderCid',"local player = FXRobbery.getPlayerBySrc(src)\n    if not player or not player.PlayerData then return false, 'Oyuncu bulunamadı.' end\n    local leaderCid")
rep(f,'        vaultDone = false,','        vaultDone = false,\n        hCfgSnapshot = FXRobbery.deepCopy(hCfg),\n        rCfgSnapshot = FXRobbery.deepCopy(FXRobbery.getRobberyCfg(rType, leaderCid) or {}),')
section(f,"lib.callback.register('fxrob:server:heistLootSpot'","RegisterNetEvent('fxrob:server:heistGuardCount'",'local hCfg = FXRobHeistServer.getConfig(rType)','local hCfg = sess.hCfgSnapshot or FXRobHeistServer.getConfig(rType) or {}')
rep(f,'local rCfg = FXRobbery.settings.robberies[rType] or {}','local rCfg = sess.rCfgSnapshot or FXRobbery.getRobberyCfg(rType, leaderCid) or {}')
rep(f,'local hCfg = FXRobHeistServer.getConfig(rType)','local hCfg = sess.hCfgSnapshot or FXRobHeistServer.getConfig(rType)')
for f,kind,n in [('server/house.lua','house',1),('server/store.lua','store',2)]:
    rep(f,f'local rCfg = FXRobbery.settings and FXRobbery.settings.robberies and FXRobbery.settings.robberies.{kind} or {{}}',f"local rCfg = FXRobbery.getRobberyCfg('{kind}', FXRobbery.getLeaderCidBySrc(src)) or {{}}",n)
f='server/atm.lua'
rep(f,'    activeAtmBySrc[src] = { key = key, method = mName }\n    local cfg = FXRobbery.settings.robberies.atm',"    local cfg = FXRobbery.getRobberyCfg('atm', FXRobbery.getLeaderCidBySrc(src)) or {}\n    activeAtmBySrc[src] = { key = key, method = mName, cfg = FXRobbery.deepCopy(cfg) }")
rep(f,'local cfg = FXRobbery.settings.robberies.atm',"local cfg = session and session.cfg or FXRobbery.getRobberyCfg('atm', FXRobbery.getLeaderCidBySrc(src)) or {}")
f='server/chopshop.lua'
rep(f,'        startedAt = now,','        startedAt = now,\n        cfgSnapshot = FXRobbery.deepCopy(cfg),',2)
rep(f,'scrapyard = FXRobbery.settings.chopshop.scrapyard,','scrapyard = (sess.cfgSnapshot or FXRobbery.settings.chopshop).scrapyard,')
section(f,"lib.callback.register('fxrob:server:chopStageDone'","RegisterNetEvent('fxrob:server:chopAbort'",'local cfg = FXRobbery.settings.chopshop','local cfg = sess.cfgSnapshot or FXRobbery.settings.chopshop')
f='server/fence.lua'
section(f,'FXRobFenceServer.buildForgerMenu =',"lib.callback.register('fxrob:server:getForgerConfig'",'    if not fg or fg.enabled == false then return nil end\n','')
section(f,'FXRobFenceServer.buildForgerMenu =',"lib.callback.register('fxrob:server:getForgerConfig'",'    local cid = player.PlayerData.citizenid','    local cid = player.PlayerData.citizenid\n    local ord = forgerOrders[cid]\n    if not ord and (not fg or fg.enabled == false) then return nil end\n    fg = fg or {}')
section(f,'FXRobFenceServer.buildForgerMenu =',"lib.callback.register('fxrob:server:getForgerConfig'",'\n    local ord = forgerOrders[cid]\n    local orderInfo','\n    local orderInfo')
rep(f,"lib.callback.register('fxrob:server:getForgerConfig', function()\n    return FXRobbery.settings.forger\nend)",'''FXRobFenceServer.getForgerConfig = function(src)
    local fg = FXRobbery.settings.forger
    local player = FXRobbery.getPlayerBySrc(src)
    local ord = player and player.PlayerData and forgerOrders[player.PlayerData.citizenid]
    if ord and (not fg or fg.enabled == false) then
        local cfg = FXRobbery.deepCopy(fg or {})
        cfg.enabled = true
        cfg.npc = FXRobbery.deepCopy(ord.npc)
        return cfg
    end
    return fg
end

lib.callback.register('fxrob:server:getForgerConfig', function(src)
    return FXRobFenceServer.getForgerConfig(src)
end)''')
rep(f,'        readyAt = os.time() + (delayMin * 60),','        readyAt = os.time() + (delayMin * 60),\n        npc = FXRobbery.deepCopy(fg.npc),')
start="lib.callback.register('fxrob:server:forgerClaim'"
section(f,start,"    local left = ord.readyAt", "    if not fg or fg.enabled == false then\n        return { ok = false, message = 'Kalpazan şu anda çalışmıyor.' }\n    end\n",'')
section(f,start,'    local left = ord.readyAt','    local ord = forgerOrders[cid]','    local ord = forgerOrders[cid]\n    if not ord and (not fg or fg.enabled == false) then\n        return { ok = false, message = \'Kalpazan şu anda çalışmıyor.\' }\n    end')
f='client/fence.lua'
rep(f,'FXRobFenceClient.spawnForgerNpc = function(cfg)\n    FXRobFenceClient.clearForgerNpc()','FXRobFenceClient.spawnForgerNpc = function(cfg)\n    cfg = lib.callback.await(\'fxrob:server:getForgerConfig\', false)\n    FXRobFenceClient.clearForgerNpc()')
section(f,"RegisterNUICallback('forgerClaim'","RegisterNetEvent('fxrob:client:syncFenceNpc'",'    cb({ ok = res and res.ok, data = res and res.data })','    if res and not res.data then\n        FXRobFenceClient.closeForgerMenu()\n        FXRobFenceClient.spawnForgerNpc()\n    end\n    cb({ ok = res and res.ok, data = res and res.data })')
manifest={}
for f in files:
    dest=stage/f
    dest.parent.mkdir(parents=True,exist_ok=True)
    dest.write_bytes(data[f].replace('\n','\r\n').encode('utf-8'))
    manifest[f]=hashlib.sha256(original[f]).hexdigest()
(stage/'original-hashes.json').write_text(json.dumps(manifest,indent=2))
print(f'Prepared {len(files)} files in {stage.resolve()}')
