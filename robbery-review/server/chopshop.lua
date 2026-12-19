FXRobChopServer = FXRobChopServer or {}

local activeChops = {}
local chopCooldowns = {}

lib.callback.register('fxrob:server:getChopConfig', function()
    return FXRobbery.settings.chopshop
end)

lib.callback.register('fxrob:server:chopStart', function(src)
    local cfg = FXRobbery.settings.chopshop
    if not cfg or cfg.enabled == false then
        return false, 'Araç parçalama sistemi şu anda kapalı.'
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    if activeChops[cid] then
        return false, 'Zaten aktif bir araç çalma görevin var.'
    end
    local now = os.time()
    if (chopCooldowns[cid] or 0) > now then
        local left = math.max(1, math.ceil((chopCooldowns[cid] - now) / 60))
        return false, ('Yeni araç görevi için %d dakika beklemelisin.'):format(left)
    end
    local scannerItem = cfg.scannerItem or 'vehicle_scanner'
    if (exports.ox_inventory:Search(src, 'count', scannerItem) or 0) < 1 then
        return false, 'Önce nalburdan Araç Sinyal Tarayıcı (vehicle_scanner) satın almalısın.'
    end

    local targets = cfg.targets or {}
    local vehs = cfg.vehicles or { 'sultan' }
    if #targets == 0 then return false, 'Hedef ev listesi boş.' end

    local pickedTarget = targets[math.random(1, #targets)]
    local pickedModel = vehs[math.random(1, #vehs)]
    local plate = ('CHP%04d'):format(math.random(1000, 9999))

    activeChops[cid] = {
        src = src,
        target = pickedTarget,
        model = pickedModel,
        plate = plate,
        hacked = false,
        stage = 0,
        startedAt = now,
        cfgSnapshot = FXRobbery.deepCopy(cfg),
    }

    return true, {
        target = pickedTarget,
        model = pickedModel,
        plate = plate,
        scrapyard = cfg.scrapyard,
    }
end)

FXRobChopServer.getGalleryPrice = function(modelHash, modelName)
    local byHash = nil
    local byName = nil
    pcall(function() byHash = exports.qbx_core:GetVehiclesByHash() end)
    pcall(function() byName = exports.qbx_core:GetVehiclesByName() end)

    local hashNum = tonumber(modelHash)
    if byHash and hashNum and byHash[hashNum] and tonumber(byHash[hashNum].price) and tonumber(byHash[hashNum].price) > 0 then
        return tonumber(byHash[hashNum].price)
    end
    if byName and type(modelName) == 'string' and modelName ~= '' then
        local key = modelName:lower()
        if byName[key] and tonumber(byName[key].price) and tonumber(byName[key].price) > 0 then
            return tonumber(byName[key].price)
        end
    end
    local cfg = FXRobbery.settings.chopshop
    return (cfg and tonumber(cfg.defaultVehiclePrice)) or 25000
end

FXRobChopServer.unlockAndGiveKeys = function(src, vehNetId)
    if not vehNetId or vehNetId == 0 then return end
    local veh = NetworkGetEntityFromNetworkId(vehNetId)
    if not veh or veh == 0 or not DoesEntityExist(veh) then return end
    Entity(veh).state:set('doorslockstate', 1, true)
    if GetResourceState('qbx_vehiclekeys') == 'started' then
        pcall(function() exports.qbx_vehiclekeys:SetLockState(veh, 'unlock') end)
        pcall(function() exports.qbx_vehiclekeys:GiveKeys(src, veh) end)
    end
end

lib.callback.register('fxrob:server:chopHackDone', function(src, success, vehNetId, modelHash)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local cid = player.PlayerData.citizenid
    local sess = activeChops[cid]
    if not sess then return { ok = false, message = 'Aktif araç görevin yok.' } end
    if not success then
        activeChops[cid] = nil
        chopCooldowns[cid] = os.time() + 180
        return { ok = false, failed = true, message = 'Hack başarısız oldu! Hedef araç silindi ve görev iptal edildi.' }
    end
    sess.hacked = true
    if tonumber(modelHash) then sess.modelHash = tonumber(modelHash) end
    FXRobChopServer.unlockAndGiveKeys(src, vehNetId)
    return {
        ok = true,
        plate = sess.plate,
        scrapyard = (sess.cfgSnapshot or FXRobbery.settings.chopshop).scrapyard,
        message = 'Hack başarılı! Araç anahtarını aldın, aracı çöpçü bölgesindeki hurdalığa götür.',
    }
end)

lib.callback.register('fxrob:server:chopPlayerVehCheck', function(src)
    local cfg = FXRobbery.settings.chopshop
    if not cfg or cfg.enabled == false then
        return false, 'Araç parçalama sistemi şu anda kapalı.'
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end
    local cid = player.PlayerData.citizenid
    if activeChops[cid] then
        return false, 'Zaten aktif bir araç parçalama görevin var.'
    end
    local now = os.time()
    if (chopCooldowns[cid] or 0) > now then
        local left = math.max(1, math.ceil((chopCooldowns[cid] - now) / 60))
        return false, ('Yeni araç parçalama için %d dakika beklemelisin.'):format(left)
    end
    return true
end)

lib.callback.register('fxrob:server:chopPlayerVehStart', function(src, plate, vehNetId, modelHash)
    local cfg = FXRobbery.settings.chopshop
    if not cfg or cfg.enabled == false then
        return { ok = false, message = 'Araç parçalama sistemi şu anda kapalı.' }
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local cid = player.PlayerData.citizenid
    if activeChops[cid] then
        return { ok = false, message = 'Zaten aktif bir araç parçalama görevin var.' }
    end
    local now = os.time()
    if (chopCooldowns[cid] or 0) > now then
        local left = math.max(1, math.ceil((chopCooldowns[cid] - now) / 60))
        return { ok = false, message = ('Yeni araç parçalama için %d dakika beklemelisin.'):format(left) }
    end

    local cleanPlate = tostring(plate or 'UNKNOWN')
    activeChops[cid] = {
        src = src,
        plate = cleanPlate,
        modelHash = tonumber(modelHash),
        isPlayerVeh = true,
        hacked = true,
        stage = 0,
        startedAt = now,
        cfgSnapshot = FXRobbery.deepCopy(cfg),
    }
    FXRobChopServer.unlockAndGiveKeys(src, vehNetId)

    return {
        ok = true,
        plate = cleanPlate,
        scrapyard = cfg.scrapyard,
        message = 'Araç kilidi kırıldı ve anahtar kopyalandı! Aracı hurdalığa götürüp parçalayabilirsin.',
    }
end)

lib.callback.register('fxrob:server:chopStageDone', function(src, stage, counts)
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local cid = player.PlayerData.citizenid
    local sess = activeChops[cid]
    if not sess or not sess.hacked then
        return { ok = false, message = 'Geçersiz parçalama oturumu.' }
    end
    local st = math.floor(tonumber(stage) or 0)
    if st ~= sess.stage + 1 or st < 1 or st > 5 then
        return { ok = false, message = 'Parçalama sırası uyumsuz.' }
    end
    sess.stage = st

    if st < 5 then
        return { ok = true, stage = st, finished = false }
    end

    local cfg = sess.cfgSnapshot or FXRobbery.settings.chopshop
    activeChops[cid] = nil
    chopCooldowns[cid] = os.time() + ((tonumber(cfg.cooldownMinutes) or 15) * 60)

    local wCnt = math.max(0, math.min(6, math.floor(tonumber(counts and counts.wheels) or 4)))
    local dCnt = math.max(0, math.min(4, math.floor(tonumber(counts and counts.doors) or 4)))
    local hCnt = math.max(0, math.min(1, math.floor(tonumber(counts and counts.hood) or 1)))
    local tCnt = math.max(0, math.min(1, math.floor(tonumber(counts and counts.trunk) or 1)))

    if wCnt > 0 then exports.ox_inventory:AddItem(src, 'car_wheel', wCnt) end
    if dCnt > 0 then exports.ox_inventory:AddItem(src, 'car_door', dCnt) end
    if hCnt > 0 then exports.ox_inventory:AddItem(src, 'car_hood', hCnt) end
    if tCnt > 0 then exports.ox_inventory:AddItem(src, 'car_trunk', tCnt) end

    local gotLockpick = false
    local chance = tonumber(cfg.advancedLockpickChance) or 45
    if math.random(1, 100) <= chance then
        if exports.ox_inventory:AddItem(src, 'advancedlockpick', 1) then
            gotLockpick = true
        end
    end

    local partsTxt = {}
    if wCnt > 0 then partsTxt[#partsTxt + 1] = wCnt .. 'x Tekerlek' end
    if dCnt > 0 then partsTxt[#partsTxt + 1] = dCnt .. 'x Kapı' end
    if hCnt > 0 then partsTxt[#partsTxt + 1] = hCnt .. 'x Kaput' end
    if tCnt > 0 then partsTxt[#partsTxt + 1] = tCnt .. 'x Bagaj' end

    local msg = ('Araç parçalandı! Envantere eklendi: %s'):format(table.concat(partsTxt, ', '))
    if gotLockpick then
        msg = msg .. ' + 1x Gelişmiş Maymuncuk!'
    end
    return {
        ok = true,
        stage = 5,
        finished = true,
        gotLockpick = gotLockpick,
        converter = cfg.converter,
        message = msg,
    }
end)

RegisterNetEvent('fxrob:server:chopAbort', function()
    local src = source
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return end
    local cid = player.PlayerData.citizenid
    if activeChops[cid] then
        activeChops[cid] = nil
        chopCooldowns[cid] = os.time() + 300
    end
end)

local PART_ORDER = {
    { item = 'car_wheel', label = 'Araç Tekerleği' },
    { item = 'car_door',  label = 'Araç Kapısı' },
    { item = 'car_hood',  label = 'Araç Kaputu' },
    { item = 'car_trunk', label = 'Araç Bagaj Kapağı' },
}

lib.callback.register('fxrob:server:getNextScrapPart', function(src)
    local total = 0
    local nextPart = nil
    for i = 1, #PART_ORDER do
        local p = PART_ORDER[i]
        local cnt = exports.ox_inventory:Search(src, 'count', p.item) or 0
        if cnt > 0 then
            total = total + cnt
            if not nextPart then
                nextPart = { item = p.item, label = p.label, count = cnt }
            end
        end
    end
    if not nextPart then
        return { ok = false, total = 0 }
    end
    return { ok = true, item = nextPart.item, label = nextPart.label, total = total }
end)

lib.callback.register('fxrob:server:convertOnePartToScrap', function(src, itemName)
    local cfg = FXRobbery.settings.chopshop
    local yields = (cfg and cfg.scrapYield) or { car_door = 1, car_wheel = 1, car_hood = 1, car_trunk = 1 }
    local perUnit = tonumber(yields[itemName])
    if not perUnit or perUnit < 1 then
        return { ok = false, message = 'Geçersiz araç parçası.' }
    end
    local cnt = exports.ox_inventory:Search(src, 'count', itemName) or 0
    if cnt < 1 then
        return { ok = false, message = 'Üzerinde bu parçadan kalmadı.' }
    end
    if not exports.ox_inventory:RemoveItem(src, itemName, 1) then
        return { ok = false, message = 'Parça envanterden alınamadı.' }
    end
    exports.ox_inventory:AddItem(src, 'scrap_metal', perUnit)

    local lbl = itemName
    for i = 1, #PART_ORDER do
        if PART_ORDER[i].item == itemName then lbl = PART_ORDER[i].label break end
    end
    return {
        ok = true,
        scrap = perUnit,
        message = ('1x %s parçalandı → +%dx Hurda (scrap_metal)'):format(lbl, perUnit),
    }
end)

lib.callback.register('fxrob:server:convertPartsToScrap', function(src)
    local cfg = FXRobbery.settings.chopshop
    local yields = (cfg and cfg.scrapYield) or { car_door = 1, car_wheel = 1, car_hood = 1, car_trunk = 1 }
    local totalScrap = 0
    local convertedParts = 0

    for itemName, perUnit in pairs(yields) do
        local cnt = exports.ox_inventory:Search(src, 'count', itemName) or 0
        if cnt > 0 then
            if exports.ox_inventory:RemoveItem(src, itemName, cnt) then
                convertedParts = convertedParts + cnt
                totalScrap = totalScrap + (cnt * (tonumber(perUnit) or 2))
            end
        end
    end

    if convertedParts == 0 then
        return { ok = false, message = 'Üzerinde dönüştürülecek araç parçası bulunmuyor.' }
    end

    exports.ox_inventory:AddItem(src, 'scrap_metal', totalScrap)
    return {
        ok = true,
        message = ('%d araç parçası işlendi → %dx Hurda (scrap_metal) envanterine eklendi.'):format(convertedParts, totalScrap),
    }
end)

AddEventHandler('playerDropped', function()
    local src = source
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return end
    activeChops[player.PlayerData.citizenid] = nil
end)
