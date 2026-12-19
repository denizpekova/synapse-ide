FXRobbery = FXRobbery or {}

local queues = { atm = {}, house = {}, store = {}, artifact = {}, jewelry = {} }
local byCitizen = {}
local lastCompletedAt = {}
local cancelCooldowns = {}
local crews = {}
local memberOf = {}
local pendingInvite = {}

FXRobbery.getLeaderCid = function(cid)
    return memberOf[cid] or cid
end

FXRobbery.getRobberyCfg = function(rType, leaderCid)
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

FXRobbery.getPlayerName = function(player)
    local ci = player and player.PlayerData and player.PlayerData.charinfo or {}
    return ((ci.firstname or 'Oyuncu') .. ' ' .. (ci.lastname or '')):gsub('^%s+', ''):gsub('%s+$', '')
end

FXRobbery.getCrewSize = function(leaderCid)
    local n = 1
    local c = crews[leaderCid]
    if c then
        for _ in pairs(c) do n = n + 1 end
    end
    return n
end

FXRobbery.getCrewSources = function(leaderCid)
    local out = {}
    local lSrc = FXRobbery.getSourceByCitizen(leaderCid)
    if lSrc then out[#out + 1] = lSrc end
    local c = crews[leaderCid]
    if c then
        for mCid in pairs(c) do
            local mSrc = FXRobbery.getSourceByCitizen(mCid)
            if mSrc then out[#out + 1] = mSrc end
        end
    end
    return out
end

FXRobbery.clearCrew = function(leaderCid)
    local c = crews[leaderCid]
    if c then
        for mCid in pairs(c) do
            memberOf[mCid] = nil
        end
    end
    crews[leaderCid] = nil
end

FXRobbery.getCrewView = function(cid)
    local leaderCid = FXRobbery.getLeaderCid(cid)
    local role = memberOf[cid] and 'member' or (crews[cid] and next(crews[cid]) and 'leader' or 'solo')
    local lSrc = FXRobbery.getSourceByCitizen(leaderCid)
    local lPlayer = lSrc and FXRobbery.getPlayerBySrc(lSrc)
    local members = {
        { cid = leaderCid, name = lPlayer and FXRobbery.getPlayerName(lPlayer) or leaderCid, role = 'leader', me = leaderCid == cid },
    }
    local c = crews[leaderCid]
    if c then
        for mCid in pairs(c) do
            local mSrc = FXRobbery.getSourceByCitizen(mCid)
            local mPlayer = mSrc and FXRobbery.getPlayerBySrc(mSrc)
            members[#members + 1] = {
                cid = mCid,
                name = mPlayer and FXRobbery.getPlayerName(mPlayer) or mCid,
                role = 'member',
                me = mCid == cid,
            }
        end
    end
    return { role = role, leaderCid = leaderCid, members = members }
end

FXRobbery.getPlayerBySrc = function(src)
    return exports.qbx_core:GetPlayer(src)
end

FXRobbery.getSourceByCitizen = function(cid)
    local p = exports.qbx_core:GetPlayerByCitizenId(cid)
    return p and p.PlayerData and p.PlayerData.source or nil
end

FXRobbery.countActiveSlots = function(rType)
    local n = 0
    for _, entry in pairs(byCitizen) do
        if entry.type == rType and (entry.state == 'ready' or entry.state == 'claimed' or entry.state == 'active') then
            n = n + 1
        end
    end
    return n
end

FXRobbery.removeFromQueue = function(rType, cid)
    local q = queues[rType]
    if not q then return end
    for i = #q, 1, -1 do
        if q[i] == cid then
            table.remove(q, i)
        end
    end
end

FXRobbery.refundItems = function(src, deposited)
    if not src or not GetPlayerName(src) or type(deposited) ~= 'table' then return end
    for itemName, count in pairs(deposited) do
        if count > 0 then
            exports.ox_inventory:AddItem(src, itemName, count)
        end
    end
end

FXRobbery.clearEntry = function(cid, shouldRefund)
    local entry = byCitizen[cid]
    if not entry then return end
    local rType = entry.type
    if rType == 'jewelry' or rType == 'artifact' then
        local crewSrcs = FXRobbery.getCrewSources(cid)
        for i = 1, #crewSrcs do
            TriggerClientEvent('fxrob:client:heistHudUpdate', crewSrcs[i], { active = false })
            TriggerClientEvent('fxrob:client:heistEnded', crewSrcs[i])
        end
    end
    FXRobbery.removeFromQueue(rType, cid)
    byCitizen[cid] = nil
    if shouldRefund and FXRobbery.getQueueCfg(entry).refundOnCancel then
        local src = FXRobbery.getSourceByCitizen(cid)
        if src then
            FXRobbery.refundItems(src, entry.deposited)
        end
    end
    FXRobbery.processQueue(rType)
end

FXRobbery.processQueue = function(rType)
    local cfg = FXRobbery.settings.robberies[rType]
    if not cfg or not cfg.enabled then return end
    local q = queues[rType]
    if not q or #q == 0 then return end

    local now = os.time()
    local cdEnd = (lastCompletedAt[rType] or 0) + ((cfg.cooldownMinutes or 0) * 60)
    if now < cdEnd then
        SetTimeout((cdEnd - now + 1) * 1000, function()
            FXRobbery.processQueue(rType)
        end)
        return
    end

    if FXRobbery.getPoliceCount() < (cfg.minPolice or 0) then
        return
    end

    while #q > 0 and FXRobbery.countActiveSlots(rType) < (cfg.maxConcurrent or 1) do
        local cid = table.remove(q, 1)
        local entry = byCitizen[cid]
        if entry and entry.state == 'queued' then
            local src = FXRobbery.getSourceByCitizen(cid)
            if not src then
                entry.offlineAt = entry.offlineAt or now
                if now - entry.offlineAt >= (FXRobbery.getQueueCfg(entry).offlineGraceSeconds or 180) then
                    byCitizen[cid] = nil
                else
                    table.insert(q, 1, cid)
                    break
                end
            else
                entry.state = 'ready'
                entry.readyAt = now
                entry.token = math.random(100000, 999999)
                local token = entry.token
                FXRobbery.sendNpcPhoneMessage(src, cid, (entry.cfgSnapshot and entry.cfgSnapshot.label) or cfg.label)

                local timeoutMs = (FXRobbery.getQueueCfg(entry).claimTimeoutSeconds or 600) * 1000
                SetTimeout(timeoutMs, function()
                    local cur = byCitizen[cid]
                    if cur and cur.token == token and cur.state == 'ready' then
                        local curSrc = FXRobbery.getSourceByCitizen(cid)
                        if curSrc then
                            exports.qbx_core:Notify(curSrc, 'Anahtar teslim alma süren doldu, sıran iptal edildi.', 'error')
                        end
                        FXRobbery.clearEntry(cid, true)
                    end
                end)
            end
        end
    end
end

FXRobbery.buildRequirements = function(rType)
    local cfg = FXRobbery.settings.robberies[rType]
    local reqs = {}
    if not cfg then return reqs end
    if cfg.requireRedCard then
        reqs[#reqs + 1] = { item = FXRobbery.getItemName('redCard'), count = 1, role = 'redCard' }
    elseif cfg.requireKey then
        reqs[#reqs + 1] = { item = FXRobbery.getItemName('key'), count = 1, role = 'key' }
    end
    if (cfg.commonLootReq or 0) > 0 then
        reqs[#reqs + 1] = { item = FXRobbery.getItemName('commonLoot'), count = cfg.commonLootReq, role = 'common' }
    end
    if (cfg.storeLootReq or 0) > 0 then
        reqs[#reqs + 1] = { item = FXRobbery.getItemName('storeLoot'), count = cfg.storeLootReq, role = 'store' }
    end
    return reqs
end

FXRobbery.getItemLabel = function(itemName)
    local ok, items = pcall(function() return exports.ox_inventory:Items() end)
    if ok and type(items) == 'table' and items[itemName] and items[itemName].label then
        return items[itemName].label
    end
    return itemName
end

FXRobbery.queuePosition = function(rType, cid)
    local q = queues[rType] or {}
    for i = 1, #q do
        if q[i] == cid then return i end
    end
    return 0
end

lib.callback.register('fxrob:server:getMenuData', function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return nil end
    local cid = player.PlayerData.citizenid
    local policeCount = FXRobbery.getPoliceCount()
    local list = {}

    local leaderCid = FXRobbery.getLeaderCid(cid)
    local teamSize = FXRobbery.getCrewSize(leaderCid)

    for rType, cfg in pairs(FXRobbery.settings.robberies) do
        local reqs = FXRobbery.buildRequirements(rType)
        local reqView = {}
        local canAfford = true
        for _, r in ipairs(reqs) do
            local have = exports.ox_inventory:Search(src, 'count', r.item) or 0
            if have < r.count then canAfford = false end
            reqView[#reqView + 1] = {
                item = r.item,
                label = FXRobbery.getItemLabel(r.item),
                need = r.count,
                have = have,
            }
        end
        local minT = tonumber(cfg.minTeam) or 1
        local maxT = tonumber(cfg.maxTeam) or 1
        list[#list + 1] = {
            type = rType,
            order = cfg.order or 99,
            enabled = cfg.enabled == true,
            label = cfg.label,
            description = cfg.description,
            minPolice = cfg.minPolice or 0,
            policeOk = policeCount >= (cfg.minPolice or 0),
            queueCount = #(queues[rType] or {}),
            activeCount = FXRobbery.countActiveSlots(rType),
            maxConcurrent = cfg.maxConcurrent or 1,
            minTeam = minT,
            maxTeam = maxT,
            teamSize = teamSize,
            teamOk = teamSize >= minT and teamSize <= maxT,
            mandatoryCombat = cfg.mandatoryCombat == true,
            canAfford = canAfford,
            requirements = reqView,
        }
    end
    table.sort(list, function(a, b) return a.order < b.order end)

    local my = byCitizen[leaderCid]
    local myView = nil
    if my then
        local cfg = my.cfgSnapshot or FXRobbery.settings.robberies[my.type]
        myView = {
            type = my.type,
            label = cfg and cfg.label or my.type,
            state = my.state,
            position = FXRobbery.queuePosition(my.type, leaderCid),
            hasWaypoint = cfg and cfg.waypoint ~= nil or false,
            isLeader = leaderCid == cid,
        }
    end

    return {
        npcName = FXRobbery.settings.npc.name,
        policeCount = policeCount,
        robberies = list,
        my = myView,
        crew = FXRobbery.getCrewView(cid),
    }
end)

lib.callback.register('fxrob:server:apply', function(src, rType)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    if memberOf[cid] then
        return false, 'Soygun başvurusunu yalnızca ekip lideri yapabilir.'
    end
    if byCitizen[cid] then
        return false, 'Zaten aktif bir soygun başvurun veya görevin var.'
    end
    local now = os.time()
    if (cancelCooldowns[cid] or 0) > now then
        local leftMin = math.max(1, math.ceil((cancelCooldowns[cid] - now) / 60))
        return false, ('Sırayı iptal ettiğin için %d dakika boyunca yeni soygun sırasına giremezsin.'):format(leftMin)
    end
    local cfg = type(rType) == 'string' and FXRobbery.settings.robberies[rType]
    if not cfg or not cfg.enabled then
        return false, 'Bu soygun şu anda kapalı.'
    end
    local teamSize = FXRobbery.getCrewSize(cid)
    local minTeam = tonumber(cfg.minTeam) or 1
    local maxTeam = tonumber(cfg.maxTeam) or 1
    if teamSize < minTeam then
        return false, ('%s için en az %d kişilik ekip gerekli (Mevcut: %d). NPC üzerinden oyuncu davet et!'):format(cfg.label, minTeam, teamSize)
    end
    if teamSize > maxTeam then
        return false, ('%s en fazla %d kişiyle yapılabilir (Ekibin: %d kişi).'):format(cfg.label, maxTeam, teamSize)
    end
    if FXRobbery.getPoliceCount() < (cfg.minPolice or 0) then
        return false, ('Yeterli polis yok (En az %d polis gerekli).'):format(cfg.minPolice or 0)
    end

    local reqs = FXRobbery.buildRequirements(rType)
    for _, r in ipairs(reqs) do
        local have = exports.ox_inventory:Search(src, 'count', r.item) or 0
        if have < r.count then
            return false, ('Yetersiz malzeme: %s (%d/%d)'):format(FXRobbery.getItemLabel(r.item), have, r.count)
        end
    end

    local deposited = {}
    for _, r in ipairs(reqs) do
        if not exports.ox_inventory:RemoveItem(src, r.item, r.count) then
            FXRobbery.refundItems(src, deposited)
            return false, 'Malzemeler alınırken hata oluştu.'
        end
        deposited[r.item] = (deposited[r.item] or 0) + r.count
    end

    byCitizen[cid] = {
        cid = cid,
        type = rType,
        state = 'queued',
        deposited = deposited,
        keyItem = cfg.requireRedCard and FXRobbery.getItemName('redCard') or FXRobbery.getItemName('key'),
        keyReturned = false,
        createdAt = os.time(),
        cfgSnapshot = FXRobbery.deepCopy(cfg),
        queueSnapshot = FXRobbery.deepCopy(FXRobbery.settings.queue),
        itemsSnapshot = FXRobbery.deepCopy(FXRobbery.settings.items),
        hCfgSnapshot = (rType == 'jewelry' or rType == 'artifact')
            and FXRobbery.deepCopy(rType == 'jewelry' and FXRobbery.settings.jewelryRobbery or FXRobbery.settings.artifactRobbery)
            or nil,
    }
    queues[rType] = queues[rType] or {}
    queues[rType][#queues[rType] + 1] = cid

    if rType == 'house' then
        FXRobbery.notifyPotentialRobbery('house')
    end

    FXRobbery.processQueue(rType)

    local cur = byCitizen[cid]
    if cur and cur.state == 'ready' then
        return true, cfg.label .. ' görevin hemen hazırlandı! Anahtarını teslim alabilirsin.'
    end
    return true, ('%s kuyruğuna eklendin. Sıran gelince telefonuna mesaj gelecek.'):format(cfg.label)
end)

lib.callback.register('fxrob:server:cancel', function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    local entry = byCitizen[cid]
    if not entry then return false, 'Aktif başvurun yok.' end
    if entry.state == 'active' then
        return false, 'Başlamış soygun iptal edilemez.'
    end
    local refund = not entry.keyReturned
    if entry.keyReturned then
        local keyItem = entry.keyItem or FXRobbery.getEntryItemName(entry, 'key')
        exports.ox_inventory:RemoveItem(src, keyItem, 1)
    end
    local cdSec = tonumber(FXRobbery.getQueueCfg(entry).cancelCooldownSeconds) or 3600
    cancelCooldowns[cid] = os.time() + cdSec
    FXRobbery.clearEntry(cid, refund)
    local cdMin = math.max(1, math.floor(cdSec / 60))
    return true, refund
        and ('Başvurun iptal edildi, eşyaların iade edildi. (%d dk bekleme süresi)'):format(cdMin)
        or ('Görev iptal edildi ve anahtar silindi. (%d dk bekleme süresi)'):format(cdMin)
end)

lib.callback.register('fxrob:server:claimKey', function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    local entry = byCitizen[cid]
    if not entry or entry.state ~= 'ready' then
        return false, 'Teslim alınacak hazır soygun anahtarın yok.'
    end

    local keyItem = entry.keyItem or FXRobbery.getEntryItemName(entry, 'key')
    if not exports.ox_inventory:AddItem(src, keyItem, 1) then
        return false, 'Envanterinde yer yok.'
    end

    entry.state = 'claimed'
    entry.keyReturned = true
    entry.claimedAt = os.time()
    local token = entry.token
    local cfg = entry.cfgSnapshot or FXRobbery.settings.robberies[entry.type]
    local qCfg = FXRobbery.getQueueCfg(entry)

    local claimedTimeoutSec = tonumber(qCfg.claimedTimeoutSeconds) or 600
    SetTimeout(claimedTimeoutSec * 1000, function()
        local cur = byCitizen[cid]
        if cur and cur.token == token and cur.state == 'claimed' then
            local curSrc = FXRobbery.getSourceByCitizen(cid)
            if curSrc then
                exports.ox_inventory:RemoveItem(curSrc, keyItem, 1)
                exports.qbx_core:Notify(curSrc, '10 dakika içinde soygunu başlatmadığın için anahtarın silindi ve görevin iptal edildi.', 'error')
            end
            FXRobbery.clearEntry(cid, false)
        end
    end)

    local activeTimeoutMs = (qCfg.activeTimeoutSeconds or 1800) * 1000
    SetTimeout(activeTimeoutMs, function()
        local cur = byCitizen[cid]
        if cur and cur.token == token and cur.state == 'active' then
            FXRobbery.clearEntry(cid, false)
        end
    end)

    local waypoint = nil
    local msg = ('%s anahtarını aldın. 10 dakika içinde soygunu başlatmalısın!'):format(cfg and cfg.label or '')
    if entry.type == 'store' then
        msg = 'Market soygunu anahtarını aldın. 10 dakika içinde istediğin bir markette soygunu başlat!'
    elseif entry.type == 'house' and FXRobHouseServer and FXRobHouseServer.pickHouse then
        local picked = FXRobHouseServer.pickHouse()
        if picked then
            entry.assignedHouseId = picked.id
            waypoint = { x = picked.coords.x, y = picked.coords.y, z = picked.coords.z }
            msg = ('Ev soygunu anahtarını aldın. Hedef bölge: %s (Maymuncuk gerekli, 10 dk süren var!)'):format(picked.label)
            TriggerClientEvent('fxrob:client:houseAssigned', src, {
                id = picked.id,
                label = picked.label,
                x = picked.coords.x,
                y = picked.coords.y,
                z = picked.coords.z,
            })
        end
    elseif cfg and cfg.waypoint then
        waypoint = cfg.waypoint
    end

    if entry.type == 'jewelry' or entry.type == 'artifact' then
        local crewSrcs = FXRobbery.getCrewSources(cid)
        local hCfg = FXRobbery.getHeistCfg(entry.type, cid)
        local subTxt = entry.type == 'jewelry'
            and 'Vangelico Kuyumcuya git ve keypad\'de [E] ile kartı okut (Korumalar içeride!)'
            or 'Sanat Galerisine git ve PC başında [E] ile Kırmızı Kartla sistemi hackle'
        for i = 1, #crewSrcs do
            TriggerClientEvent('fxrob:client:heistHudUpdate', crewSrcs[i], {
                active = true,
                phase = 'approach',
                title = (cfg and cfg.label) or 'Soygun',
                subtitle = subTxt,
                crewCount = #crewSrcs,
                waypoint = waypoint,
            })
        end
        if hCfg then
            TriggerClientEvent('fxrob:client:heistPrepare', src, {
                type = entry.type,
                center = hCfg.center,
                guardModel = hCfg.guardModel or 's_m_m_armoured_01',
                guardWeapon = hCfg.guardWeapon or 'WEAPON_CARBINERIFLE',
                guardSpawns = hCfg.guardSpawns or {},
            })
        end
    end

    return true, {
        message = msg,
        waypoint = waypoint,
        type = entry.type,
    }
end)

FXRobbery.canStart = function(src, rType)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    local leaderCid = FXRobbery.getLeaderCid(cid)
    local entry = byCitizen[leaderCid]
    if not entry or entry.type ~= rType then
        return false, 'Bu soygun için NPC üzerinden alınmış aktif bir görevin yok.'
    end
    if entry.state ~= 'claimed' and entry.state ~= 'active' then
        return false, 'Önce NPC\'ye gidip soygun anahtarını/kartını teslim almalısın.'
    end
    local cfg = entry.cfgSnapshot or FXRobbery.settings.robberies[rType]
    if entry.state == 'claimed' then
        if leaderCid ~= cid then
            return false, 'Soygunu ekip lideri başlatmalıdır.'
        end
        if cfg and (cfg.requireKey or cfg.requireRedCard) then
            local keyItem = entry.keyItem or FXRobbery.getEntryItemName(entry, cfg.requireRedCard and 'redCard' or 'key')
            local count = exports.ox_inventory:Search(src, 'count', keyItem) or 0
            if count < 1 then
                return false, ('Üzerinde %s bulunmuyor.'):format(FXRobbery.getItemLabel(keyItem))
            end
        end
    end
    return true
end

FXRobbery.startContract = function(src, rType, coords)
    local ok, err = FXRobbery.canStart(src, rType)
    if not ok then
        exports.qbx_core:Notify(src, err, 'error')
        return false, err
    end
    local player = FXRobbery.getPlayerBySrc(src)
    local cid = player.PlayerData.citizenid
    local leaderCid = FXRobbery.getLeaderCid(cid)
    local entry = byCitizen[leaderCid]
    if entry.state == 'claimed' then
        local cfg = entry.cfgSnapshot or FXRobbery.settings.robberies[rType]
        if cfg and (cfg.requireKey or cfg.requireRedCard) and FXRobbery.getQueueCfg(entry).consumeKeyOnStart ~= false then
            local keyItem = entry.keyItem or FXRobbery.getEntryItemName(entry, cfg.requireRedCard and 'redCard' or 'key')
            if not exports.ox_inventory:RemoveItem(src, keyItem, 1) then
                exports.qbx_core:Notify(src, ('Üzerinde %s bulunmuyor.'):format(FXRobbery.getItemLabel(keyItem)), 'error')
                return false, 'Gerekli anahtar/kart bulunmuyor.'
            end
            exports.qbx_core:Notify(src, FXRobbery.getItemLabel(keyItem) .. ' kullanıldı.', 'inform')
        end
        entry.state = 'active'
        entry.startedAt = os.time()
        local ped = GetPlayerPed(src)
        local pos = coords or (ped ~= 0 and GetEntityCoords(ped)) or nil
        FXRobbery.notifyActiveRobbery(rType, pos)
    end
    return true
end

FXRobbery.getEntry = function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return nil end
    return byCitizen[FXRobbery.getLeaderCid(player.PlayerData.citizenid)]
end

FXRobbery.grantProgressionLoot = function(src, rType)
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

FXRobbery.completeContract = function(src, rType, grantLoot)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local entry = byCitizen[leaderCid]
    if not entry or entry.type ~= rType then return false end
    if grantLoot ~= false then
        FXRobbery.grantProgressionLoot(src, rType)
    end
    if FXRobbery.clearRobberyDispatch then
        FXRobbery.clearRobberyDispatch(rType)
    end
    lastCompletedAt[rType] = os.time()
    byCitizen[leaderCid] = nil
    FXRobbery.removeFromQueue(rType, leaderCid)
    FXRobbery.processQueue(rType)
    return true
end

lib.callback.register('fxrob:server:getCrewCandidates', function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return {} end
    local cid = player.PlayerData.citizenid
    if memberOf[cid] then return {} end
    local myPed = GetPlayerPed(src)
    local myCoords = GetEntityCoords(myPed)
    local out = {}
    for _, id in ipairs(GetPlayers()) do
        local tSrc = tonumber(id)
        if tSrc and tSrc ~= src then
            local other = FXRobbery.getPlayerBySrc(tSrc)
            if other then
                local oCid = other.PlayerData.citizenid
                if not memberOf[oCid] and not crews[oCid] and not byCitizen[oCid] then
                    local oPed = GetPlayerPed(tSrc)
                    if oPed ~= 0 and #(GetEntityCoords(oPed) - myCoords) <= 15.0 then
                        out[#out + 1] = { src = tSrc, name = FXRobbery.getPlayerName(other) }
                    end
                end
            end
        end
    end
    return out
end)

lib.callback.register('fxrob:server:inviteCrew', function(src, targetSrc)
    local leader = FXRobbery.getPlayerBySrc(src)
    local target = tonumber(targetSrc) and FXRobbery.getPlayerBySrc(tonumber(targetSrc))
    if not leader or not target then return false, 'Oyuncu bulunamadı.' end
    local lCid = leader.PlayerData.citizenid
    local tCid = target.PlayerData.citizenid
    if memberOf[lCid] then return false, 'Yalnızca ekip lideri davet gönderebilir.' end
    if pendingInvite[lCid] then return false, 'Zaten bekleyen bir davetin var.' end
    if memberOf[tCid] or crews[tCid] or byCitizen[tCid] then return false, 'Bu oyuncu zaten başka bir ekipte veya soygunda.' end
    local limit = 6
    if byCitizen[lCid] then
        local rCfg = byCitizen[lCid].cfgSnapshot or FXRobbery.settings.robberies[byCitizen[lCid].type]
        limit = rCfg and rCfg.maxTeam or 1
    end
    if FXRobbery.getCrewSize(lCid) >= limit then
        return false, ('Ekip kapasitesi dolu (Maks. %d kişi).'):format(limit)
    end
    pendingInvite[lCid] = true
    local accepted = lib.callback.await('fxrob:client:confirmInvite', tonumber(targetSrc), FXRobbery.getPlayerName(leader))
    pendingInvite[lCid] = nil
    if not accepted then
        return false, FXRobbery.getPlayerName(target) .. ' daveti reddetti.'
    end
    if memberOf[tCid] or crews[tCid] or byCitizen[tCid] or FXRobbery.getCrewSize(lCid) >= limit then
        return false, 'Davet sırasında ekip durumu değişti.'
    end
    crews[lCid] = crews[lCid] or {}
    crews[lCid][tCid] = true
    memberOf[tCid] = lCid
    exports.qbx_core:Notify(tonumber(targetSrc), FXRobbery.getPlayerName(leader) .. ' soygun ekibine katıldın.', 'success')
    return true, FXRobbery.getPlayerName(target) .. ' ekibe katıldı.'
end)

lib.callback.register('fxrob:server:kickCrew', function(src, targetCid)
    local leader = FXRobbery.getPlayerBySrc(src)
    if not leader then return false, 'Oyuncu bulunamadı.' end
    local lCid = leader.PlayerData.citizenid
    if not crews[lCid] or not crews[lCid][targetCid] then return false, 'Üye bulunamadı.' end
    crews[lCid][targetCid] = nil
    memberOf[targetCid] = nil
    local tSrc = FXRobbery.getSourceByCitizen(targetCid)
    if tSrc then exports.qbx_core:Notify(tSrc, 'Soygun ekibinden çıkarıldın.', 'inform') end
    return true, 'Üye ekipten çıkarıldı.'
end)

lib.callback.register('fxrob:server:leaveCrew', function(src)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    if memberOf[cid] then
        local lCid = memberOf[cid]
        if crews[lCid] then crews[lCid][cid] = nil end
        memberOf[cid] = nil
        return true, 'Soygun ekibinden ayrıldın.'
    elseif crews[cid] then
        FXRobbery.clearCrew(cid)
        return true, 'Soygun ekibi dağıtıldı.'
    end
    return false, 'Bir ekipte değilsin.'
end)

exports('CanStart', FXRobbery.canStart)
exports('StartContract', FXRobbery.startContract)
exports('CompleteContract', FXRobbery.completeContract)
exports('GrantProgressionLoot', FXRobbery.grantProgressionLoot)
exports('NotifyActiveRobbery', FXRobbery.notifyActiveRobbery)

AddEventHandler('playerDropped', function()
    local src = source
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return end
    local cid = player.PlayerData.citizenid
    local entry = byCitizen[cid]
    if not entry then return end
    entry.offlineAt = os.time()
    local token = entry.token
    local graceMs = (FXRobbery.getQueueCfg(entry).offlineGraceSeconds or 180) * 1000
    SetTimeout(graceMs, function()
        local cur = byCitizen[cid]
        if cur and cur.token == token and not FXRobbery.getSourceByCitizen(cid) then
            FXRobbery.clearEntry(cid, false)
        end
    end)
end)
