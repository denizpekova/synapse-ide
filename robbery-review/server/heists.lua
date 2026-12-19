FXRobHeistServer = FXRobHeistServer or {}

local activeHeists = {}

FXRobHeistServer.getConfig = function(rType)
    if rType == 'jewelry' then
        return FXRobbery.settings.jewelryRobbery
    elseif rType == 'artifact' then
        return FXRobbery.settings.artifactRobbery
    end
    return nil
end

lib.callback.register('fxrob:server:getHeistCenters', function()
    return {
        jewelry = FXRobbery.settings.jewelryRobbery and FXRobbery.settings.jewelryRobbery.center,
        artifact = FXRobbery.settings.artifactRobbery and FXRobbery.settings.artifactRobbery.center,
    }
end)

lib.callback.register('fxrob:server:heistCanStart', function(src, rType)
    if rType ~= 'jewelry' and rType ~= 'artifact' then
        return false, 'Geçersiz soygun türü.'
    end
    return FXRobbery.canStart(src, rType)
end)

FXRobHeistServer.broadcastHud = function(leaderCid, sess)
    local crewSrcs = FXRobbery.getCrewSources(leaderCid)
    if not sess then
        for i = 1, #crewSrcs do
            TriggerClientEvent('fxrob:client:heistHudUpdate', crewSrcs[i], { active = false })
        end
        return
    end
    local rCfg = sess.rCfgSnapshot or FXRobbery.getRobberyCfg(sess.type, leaderCid) or {}
    local hud = {
        active = true,
        type = sess.type,
        title = rCfg.label or (sess.type == 'jewelry' and 'Kuyumcu Soygunu' or 'Sanat / Tarihi Eser Soygunu'),
        crewCount = #crewSrcs,
        guardsAlive = sess.guardsAlive or 0,
        guardsTotal = sess.guardsTotal or 0,
        guardsCleared = sess.guardsCleared == true,
        lootedCount = sess.lootedCount or 0,
        totalSpots = sess.totalSpots or 0,
    }
    for i = 1, #crewSrcs do
        TriggerClientEvent('fxrob:client:heistHudUpdate', crewSrcs[i], hud)
    end
end

lib.callback.register('fxrob:server:heistStart', function(src, rType)
    if rType ~= 'jewelry' and rType ~= 'artifact' then
        return false, 'Geçersiz soygun türü.'
    end
    local preLeaderCid = FXRobbery.getLeaderCidBySrc(src)
    if not preLeaderCid then return false, 'Oyuncu bulunamadı.' end
    local hCfg = FXRobbery.getHeistCfg(rType, preLeaderCid)
    if not hCfg then return false, 'Soygun ayarları bulunamadı.' end

    local ok, err = FXRobbery.startContract(src, rType, hCfg.center and vec3(hCfg.center.x, hCfg.center.y, hCfg.center.z) or nil)
    if not ok then return false, err end

    local player = FXRobbery.getPlayerBySrc(src)
    if not player or not player.PlayerData then return false, 'Oyuncu bulunamadı.' end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local spots = rType == 'jewelry' and (hCfg.vitrines or {}) or (hCfg.cases or {})
    local looted = {}
    for i = 1, #spots do looted[i] = false end
    local gTotal = #(hCfg.guardSpawns or {})

    activeHeists[leaderCid] = {
        type = rType,
        leaderCid = leaderCid,
        looted = looted,
        lootedCount = 0,
        totalSpots = #spots,
        guardsTotal = gTotal,
        guardsAlive = gTotal,
        guardsCleared = gTotal == 0,
        vaultDone = false,
        hCfgSnapshot = FXRobbery.deepCopy(hCfg),
        rCfgSnapshot = FXRobbery.deepCopy(FXRobbery.getRobberyCfg(rType, leaderCid) or {}),
    }

    local payload = {
        type = rType,
        center = hCfg.center,
        vaultCoords = hCfg.vaultCoords,
        spots = spots,
        guardModel = hCfg.guardModel or 's_m_m_armoured_01',
        guardWeapon = hCfg.guardWeapon or 'WEAPON_CARBINERIFLE',
        guardSpawns = hCfg.guardSpawns or {},
    }
    local crewSrcs = FXRobbery.getCrewSources(leaderCid)
    for i = 1, #crewSrcs do
        TriggerClientEvent('fxrob:client:heistStarted', crewSrcs[i], payload, crewSrcs[i] == src)
    end
    if rType == 'jewelry' then
        TriggerClientEvent('fxrob:client:setVangelicoDoors', -1, true)
    end
    TriggerClientEvent('fxrob:client:heistAlarm', -1, rType, true, hCfg.center)
    FXRobHeistServer.broadcastHud(leaderCid, activeHeists[leaderCid])
    return true, payload
end)

lib.callback.register('fxrob:server:heistLootSpot', function(src, rType, idx)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local sess = activeHeists[leaderCid]
    if not sess or sess.type ~= rType then
        return { ok = false, message = 'Aktif soygun bulunamadı.' }
    end
    local i = tonumber(idx)
    if not i or sess.looted[i] ~= false then
        return { ok = false, message = 'Bu vitrin zaten soyuldu.' }
    end
    sess.looted[i] = true
    sess.lootedCount = sess.lootedCount + 1

    local hCfg = sess.hCfgSnapshot or FXRobHeistServer.getConfig(rType) or {}
    local spots = rType == 'jewelry' and (hCfg.vitrines or {}) or (hCfg.cases or {})
    local spot = spots[i]
    local pool = rType == 'jewelry' and (hCfg.vitrineLoot or {}) or (hCfg.caseLoot or {})
    local rewardLabel = ''
    local pick = nil
    if rType == 'artifact' and spot and spot.kind == 'painting' then
        pick = 'royal_painting'
    elseif rType == 'artifact' and spot and spot.kind == 'statue' then
        pick = 'antique_vase'
    elseif #pool > 0 then
        pick = pool[math.random(1, #pool)]
    end
    if pick then
        local cnt = rType == 'artifact' and math.random(1, 2) or math.random(1, 2)
        if exports.ox_inventory:AddItem(src, pick, cnt) then
            rewardLabel = ('%dx %s'):format(cnt, FXRobbery.getItemLabel(pick))
        end
    end
    if rType == 'artifact' and spot and spot.kind == 'statue' then
        TriggerClientEvent('fxrob:client:heistStatueTaken', -1, spot)
    end
    local crewSrcs = FXRobbery.getCrewSources(leaderCid)
    for j = 1, #crewSrcs do
        TriggerClientEvent('fxrob:client:heistSpotDone', crewSrcs[j], i)
    end
    FXRobHeistServer.broadcastHud(leaderCid, sess)
    return {
        ok = true,
        message = rewardLabel ~= '' and (rewardLabel .. ' elde edildi!') or 'Vitrin boşaltıldı!',
    }
end)

RegisterNetEvent('fxrob:server:heistGuardCount', function(rType, aliveCount)
    local src = source
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local sess = activeHeists[leaderCid]
    if not sess or sess.type ~= rType then return end
    local n = math.max(0, math.floor(tonumber(aliveCount) or 0))
    if sess.guardsAlive == n then return end
    sess.guardsAlive = n
    FXRobHeistServer.broadcastHud(leaderCid, sess)
end)

RegisterNetEvent('fxrob:server:heistGuardsCleared', function(rType)
    local src = source
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local sess = activeHeists[leaderCid]
    if not sess or sess.type ~= rType or sess.guardsCleared then return end
    sess.guardsCleared = true
    sess.guardsAlive = 0
    local crewSrcs = FXRobbery.getCrewSources(leaderCid)
    for i = 1, #crewSrcs do
        TriggerClientEvent('fxrob:client:heistGuardsCleared', crewSrcs[i])
        exports.qbx_core:Notify(crewSrcs[i], 'Tüm silahlı korumalar etkisiz hale getirildi! Ana kasayı açabilirsiniz.', 'success')
    end
    FXRobHeistServer.broadcastHud(leaderCid, sess)
end)

lib.callback.register('fxrob:server:heistFinishVault', function(src, rType)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local leaderCid = FXRobbery.getLeaderCid(player.PlayerData.citizenid)
    local sess = activeHeists[leaderCid]
    if not sess or sess.type ~= rType then
        return { ok = false, message = 'Aktif soygun bulunamadı.' }
    end
    if not sess.guardsCleared then
        return { ok = false, message = 'Zorunlu çatışma! Önce tüm silahlı korumaları etkisiz hale getirmelisin.' }
    end
    if sess.vaultDone then
        return { ok = false, message = 'Ana kasa zaten açıldı.' }
    end
    sess.vaultDone = true
    activeHeists[leaderCid] = nil

    local rCfg = sess.rCfgSnapshot or FXRobbery.getRobberyCfg(rType, leaderCid) or {}
    local cMin = tonumber(rCfg.rewardCashMin) or 12000
    local cMax = math.max(cMin, tonumber(rCfg.rewardCashMax) or 25000)
    local totalCash = math.random(cMin, cMax)

    local crewSrcs = FXRobbery.getCrewSources(leaderCid)
    local share = math.max(1, math.floor(totalCash / math.max(1, #crewSrcs)))
    for i = 1, #crewSrcs do
        local p = FXRobbery.getPlayerBySrc(crewSrcs[i])
        if p then
            p.Functions.AddMoney('cash', share, 'fx_robbery_' .. rType)
            exports.qbx_core:Notify(crewSrcs[i], ('%s tamamlandı! Payın: $%d nakit'):format(rCfg.label or 'Soygun', share), 'success')
        end
        TriggerClientEvent('fxrob:client:heistEnded', crewSrcs[i])
    end
    FXRobHeistServer.broadcastHud(leaderCid, nil)
    TriggerClientEvent('fxrob:client:heistAlarm', -1, rType, false)

    local hCfg = sess.hCfgSnapshot or FXRobHeistServer.getConfig(rType)
    local cleanCenter = hCfg and hCfg.center
    if cleanCenter and cleanCenter.x then
        SetTimeout(300000, function()
            TriggerClientEvent('fxrob:client:heistCleanupArea', -1, cleanCenter, 45.0)
        end)
    end

    FXRobbery.completeContract(src, rType, false)
    return { ok = true, cash = share }
end)
