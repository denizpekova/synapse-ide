FXRobbery = FXRobbery or {}

local sharedDefaults = require 'config.shared'
local serverDefaults = require 'config.server'
local KVP_KEY = 'fx_robbery:settings:v1'

FXRobbery.deepCopy = function(val)
    if type(val) ~= 'table' then return val end
    local copy = {}
    for k, v in pairs(val) do
        copy[k] = FXRobbery.deepCopy(v)
    end
    return copy
end

FXRobbery.mergeTable = function(base, override)
    if type(override) ~= 'table' then return base end
    for k, v in pairs(override) do
        if type(v) == 'table' and type(base[k]) == 'table' then
            FXRobbery.mergeTable(base[k], v)
        else
            base[k] = v
        end
    end
    return base
end

FXRobbery.buildDefaults = function()
    local c = sharedDefaults.npc.coords
    local data = {
        npc = {
            name = sharedDefaults.npc.name,
            model = sharedDefaults.npc.model,
            x = c.x,
            y = c.y,
            z = c.z,
            w = c.w,
            scenario = sharedDefaults.npc.scenario,
        },
        items = FXRobbery.deepCopy(sharedDefaults.items),
        queue = FXRobbery.deepCopy(sharedDefaults.queue),
        robberies = {},
        jewelryRobbery = FXRobbery.deepCopy(sharedDefaults.jewelryRobbery),
        artifactRobbery = FXRobbery.deepCopy(sharedDefaults.artifactRobbery),
        chopshop = FXRobbery.deepCopy(sharedDefaults.chopshop),
        fence = FXRobbery.deepCopy(sharedDefaults.fence),
        forger = FXRobbery.deepCopy(sharedDefaults.forger),
    }
    for rType, cfg in pairs(sharedDefaults.robberies) do
        local entry = FXRobbery.deepCopy(cfg)
        if cfg.waypoint then
            entry.waypoint = { x = cfg.waypoint.x, y = cfg.waypoint.y, z = cfg.waypoint.z }
        end
        data.robberies[rType] = entry
    end
    return data
end

FXRobbery.settings = FXRobbery.buildDefaults()
FXRobbery.serverConfig = serverDefaults

local rawSaved = GetResourceKvpString(KVP_KEY)
if rawSaved and rawSaved ~= '' then
    local ok, decoded = pcall(json.decode, rawSaved)
    if ok and type(decoded) == 'table' then
        FXRobbery.mergeTable(FXRobbery.settings, decoded)
    end
end
FXRobbery.settings.robberies.truck = nil
if FXRobbery.settings.robberies.atm then
    FXRobbery.settings.robberies.atm.rewardItem = 'microchip'
    FXRobbery.settings.robberies.atm.minTeam = 1
    FXRobbery.settings.robberies.atm.maxTeam = 1
end
if FXRobbery.settings.robberies.house then
    FXRobbery.settings.robberies.house.rewardItem = 'cardTemplate'
    FXRobbery.settings.robberies.house.minTeam = 1
    FXRobbery.settings.robberies.house.maxTeam = 1
end
if FXRobbery.settings.robberies.store then
    FXRobbery.settings.robberies.store.rewardItem = 'safeCircuit'
    FXRobbery.settings.robberies.store.commonLootReq = 0
    FXRobbery.settings.robberies.store.minTeam = 2
    FXRobbery.settings.robberies.store.maxTeam = 2
end
if FXRobbery.settings.robberies.artifact then
    FXRobbery.settings.robberies.artifact.minTeam = 1
    FXRobbery.settings.robberies.artifact.maxTeam = 4
end
if FXRobbery.settings.robberies.jewelry then
    FXRobbery.settings.robberies.jewelry.minTeam = 1
    FXRobbery.settings.robberies.jewelry.maxTeam = 6
end
FXRobbery.settings.items.microchip = FXRobbery.settings.items.microchip or 'microchip'
FXRobbery.settings.items.cardTemplate = FXRobbery.settings.items.cardTemplate or 'card_template'
FXRobbery.settings.items.safeCircuit = FXRobbery.settings.items.safeCircuit or 'safe_circuit'
FXRobbery.settings.items.redCard = FXRobbery.settings.items.redCard or 'red_keycard'
if FXRobbery.settings.chopshop and sharedDefaults.chopshop and sharedDefaults.chopshop.targets then
    if FXRobbery.settings.chopshop.targetsVersion ~= 2 then
        FXRobbery.settings.chopshop.targets = FXRobbery.deepCopy(sharedDefaults.chopshop.targets)
        FXRobbery.settings.chopshop.targetsVersion = 2
    end
    if FXRobbery.settings.chopshop.converterVersion ~= 2 and sharedDefaults.chopshop.converter then
        FXRobbery.settings.chopshop.converter = FXRobbery.deepCopy(sharedDefaults.chopshop.converter)
        FXRobbery.settings.chopshop.converterVersion = 2
    end
    if FXRobbery.settings.chopshop.yieldVersion ~= 2 and sharedDefaults.chopshop.scrapYield then
        FXRobbery.settings.chopshop.scrapYield = FXRobbery.deepCopy(sharedDefaults.chopshop.scrapYield)
        FXRobbery.settings.chopshop.yieldVersion = 2
    end
end
if FXRobbery.settings.jewelryRobbery and sharedDefaults.jewelryRobbery and FXRobbery.settings.jewelryRobbery.guardsVersion ~= 3 then
    FXRobbery.settings.jewelryRobbery.guardSpawns = FXRobbery.deepCopy(sharedDefaults.jewelryRobbery.guardSpawns)
    FXRobbery.settings.jewelryRobbery.center = FXRobbery.deepCopy(sharedDefaults.jewelryRobbery.center)
    FXRobbery.settings.jewelryRobbery.guardsVersion = 3
end
if FXRobbery.settings.artifactRobbery and sharedDefaults.artifactRobbery and FXRobbery.settings.artifactRobbery.artGalleryVersion ~= 3 then
    FXRobbery.settings.artifactRobbery = FXRobbery.deepCopy(sharedDefaults.artifactRobbery)
    FXRobbery.settings.artifactRobbery.artGalleryVersion = 3
    if FXRobbery.settings.robberies.artifact and sharedDefaults.robberies.artifact and sharedDefaults.robberies.artifact.waypoint then
        local wp = sharedDefaults.robberies.artifact.waypoint
        FXRobbery.settings.robberies.artifact.waypoint = { x = wp.x, y = wp.y, z = wp.z }
    end
end
if FXRobbery.settings.fence and FXRobbery.settings.fence.pricesVersion ~= 2 then
    local priceMap = { ['10kgoldchain'] = 3200, ['rolex'] = 3800, ['diamond_ring'] = 4200 }
    local labelMap = { ['rolex'] = 'Golden Watch (Rolex)' }
    for i = 1, #(FXRobbery.settings.fence.items or {}) do
        local it = FXRobbery.settings.fence.items[i]
        if priceMap[it.item] then it.price = priceMap[it.item] end
        if labelMap[it.item] then it.label = labelMap[it.item] end
    end
    FXRobbery.settings.fence.pricesVersion = 2
end
if not FXRobbery.settings.forger and sharedDefaults.forger then
    FXRobbery.settings.forger = FXRobbery.deepCopy(sharedDefaults.forger)
end
if FXRobbery.settings.forger and sharedDefaults.forger and FXRobbery.settings.forger.itemsVersion ~= 2 then
    FXRobbery.settings.forger.acceptedItems = FXRobbery.deepCopy(sharedDefaults.forger.acceptedItems)
    FXRobbery.settings.forger.itemsVersion = 2
end

FXRobbery.saveSettings = function()
    SetResourceKvp(KVP_KEY, json.encode(FXRobbery.settings))
    TriggerClientEvent('fxrob:client:syncNpc', -1, FXRobbery.settings.npc)
    TriggerClientEvent('fxrob:client:syncChopNpcs', -1, FXRobbery.settings.chopshop)
    TriggerClientEvent('fxrob:client:syncFenceNpc', -1, FXRobbery.settings.fence)
    TriggerClientEvent('fxrob:client:syncForgerNpc', -1, FXRobbery.settings.forger)
    TriggerClientEvent('fxrob:client:syncHeistCenters', -1, {
        jewelry = FXRobbery.settings.jewelryRobbery and FXRobbery.settings.jewelryRobbery.center,
        artifact = FXRobbery.settings.artifactRobbery and FXRobbery.settings.artifactRobbery.center,
    })
end

FXRobbery.isAdmin = function(src)
    return IsPlayerAceAllowed(tostring(src), 'god')
end

FXRobbery.getItemName = function(slotKey)
    return FXRobbery.settings.items[slotKey] or slotKey
end

lib.callback.register('fxrob:getNpc', function()
    return FXRobbery.settings.npc
end)

lib.callback.register('fxrob:admin:get', function(src)
    if not FXRobbery.isAdmin(src) then return nil end
    return FXRobbery.settings
end)

lib.callback.register('fxrob:admin:saveItems', function(src, items)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(items) ~= 'table' then return false, 'Geçersiz veri.' end
    if type(items.key) == 'string' and items.key ~= '' then FXRobbery.settings.items.key = items.key end
    if type(items.commonLoot) == 'string' and items.commonLoot ~= '' then FXRobbery.settings.items.commonLoot = items.commonLoot end
    if type(items.storeLoot) == 'string' and items.storeLoot ~= '' then FXRobbery.settings.items.storeLoot = items.storeLoot end
    FXRobbery.saveSettings()
    return true, 'Eşya ayarları kaydedildi.'
end)

lib.callback.register('fxrob:admin:saveRobbery', function(src, rType, patch)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local target = type(rType) == 'string' and FXRobbery.settings.robberies[rType]
    if not target or type(patch) ~= 'table' then return false, 'Geçersiz soygun türü.' end
    if type(patch.enabled) == 'boolean' then target.enabled = patch.enabled end
    if tonumber(patch.maxConcurrent) then target.maxConcurrent = math.max(1, math.floor(tonumber(patch.maxConcurrent))) end
    if tonumber(patch.cooldownMinutes) then target.cooldownMinutes = math.max(0, math.floor(tonumber(patch.cooldownMinutes))) end
    if tonumber(patch.minPolice) then target.minPolice = math.max(0, math.floor(tonumber(patch.minPolice))) end
    if tonumber(patch.commonLootReq) then target.commonLootReq = math.max(0, math.floor(tonumber(patch.commonLootReq))) end
    if tonumber(patch.storeLootReq) then target.storeLootReq = math.max(0, math.floor(tonumber(patch.storeLootReq))) end
    if tonumber(patch.rewardItemMin) then target.rewardItemMin = math.max(0, math.floor(tonumber(patch.rewardItemMin))) end
    if tonumber(patch.rewardItemMax) then target.rewardItemMax = math.max(target.rewardItemMin or 0, math.floor(tonumber(patch.rewardItemMax))) end
    if tonumber(patch.rewardCashMin) then target.rewardCashMin = math.max(0, math.floor(tonumber(patch.rewardCashMin))) end
    if tonumber(patch.rewardCashMax) then target.rewardCashMax = math.max(target.rewardCashMin or 0, math.floor(tonumber(patch.rewardCashMax))) end
    if tonumber(patch.registerCashMin) then target.registerCashMin = math.max(0, math.floor(tonumber(patch.registerCashMin))) end
    if tonumber(patch.registerCashMax) then target.registerCashMax = math.max(target.registerCashMin or 0, math.floor(tonumber(patch.registerCashMax))) end
    FXRobbery.saveSettings()
    return true, target.label .. ' ayarları güncellendi.'
end)

lib.callback.register('fxrob:admin:setNpc', function(src)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local ped = GetPlayerPed(src)
    if ped == 0 or not DoesEntityExist(ped) then return false, 'Konum alınamadı.' end
    local c = GetEntityCoords(ped)
    local h = GetEntityHeading(ped)
    FXRobbery.settings.npc.x = c.x
    FXRobbery.settings.npc.y = c.y
    FXRobbery.settings.npc.z = c.z - 1.0
    FXRobbery.settings.npc.w = h
    FXRobbery.saveSettings()
    return true, 'Soygun NPC konumu güncellendi.'
end)

lib.callback.register('fxrob:admin:saveQueue', function(src, patch)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(patch) ~= 'table' then return false, 'Geçersiz veri.' end
    if tonumber(patch.claimTimeoutSeconds) then FXRobbery.settings.queue.claimTimeoutSeconds = math.max(60, math.floor(tonumber(patch.claimTimeoutSeconds))) end
    if tonumber(patch.offlineGraceSeconds) then FXRobbery.settings.queue.offlineGraceSeconds = math.max(30, math.floor(tonumber(patch.offlineGraceSeconds))) end
    if type(patch.refundOnCancel) == 'boolean' then FXRobbery.settings.queue.refundOnCancel = patch.refundOnCancel end
    if type(patch.consumeKeyOnStart) == 'boolean' then FXRobbery.settings.queue.consumeKeyOnStart = patch.consumeKeyOnStart end
    FXRobbery.saveSettings()
    return true, 'Kuyruk ayarları kaydedildi.'
end)

lib.callback.register('fxrob:admin:setPoint', function(src, pointKey)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local ped = GetPlayerPed(src)
    if ped == 0 or not DoesEntityExist(ped) then return false, 'Konum alınamadı.' end
    local c = GetEntityCoords(ped)
    local h = GetEntityHeading(ped)
    if pointKey == 'chopNpc' then
        FXRobbery.settings.chopshop.npc.x = c.x
        FXRobbery.settings.chopshop.npc.y = c.y
        FXRobbery.settings.chopshop.npc.z = c.z - 1.0
        FXRobbery.settings.chopshop.npc.w = h
        FXRobbery.saveSettings()
        return true, 'Araç Parçalama Görev NPC konumu güncellendi.'
    elseif pointKey == 'scrapyard' then
        FXRobbery.settings.chopshop.scrapyard.x = c.x
        FXRobbery.settings.chopshop.scrapyard.y = c.y
        FXRobbery.settings.chopshop.scrapyard.z = c.z
        FXRobbery.saveSettings()
        return true, 'Hurdalık (Parçalama) konumu güncellendi.'
    elseif pointKey == 'converter' then
        FXRobbery.settings.chopshop.converter.x = c.x
        FXRobbery.settings.chopshop.converter.y = c.y
        FXRobbery.settings.chopshop.converter.z = c.z - 1.0
        FXRobbery.settings.chopshop.converter.w = h
        FXRobbery.saveSettings()
        return true, 'Hurda Dönüşüm NPC konumu güncellendi.'
    elseif pointKey == 'jewelry' then
        FXRobbery.settings.jewelryRobbery.center = { x = c.x, y = c.y, z = c.z }
        FXRobbery.settings.robberies.jewelry.waypoint = { x = c.x, y = c.y, z = c.z }
        FXRobbery.saveSettings()
        return true, 'Kuyumcu soygun merkezi güncellendi.'
    elseif pointKey == 'artifact' then
        FXRobbery.settings.artifactRobbery.center = { x = c.x, y = c.y, z = c.z }
        FXRobbery.settings.robberies.artifact.waypoint = { x = c.x, y = c.y, z = c.z }
        FXRobbery.saveSettings()
        return true, 'Tarihi Eser soygun merkezi güncellendi.'
    end
    return false, 'Geçersiz nokta.'
end)

lib.callback.register('fxrob:admin:saveChopshop', function(src, patch)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(patch) ~= 'table' then return false, 'Geçersiz veri.' end
    local ch = FXRobbery.settings.chopshop
    if type(patch.enabled) == 'boolean' then ch.enabled = patch.enabled end
    if tonumber(patch.cooldownMinutes) then ch.cooldownMinutes = math.max(0, math.floor(tonumber(patch.cooldownMinutes))) end
    if tonumber(patch.advancedLockpickChance) then ch.advancedLockpickChance = math.max(0, math.min(100, math.floor(tonumber(patch.advancedLockpickChance)))) end
    if tonumber(patch.doorScrap) then ch.scrapYield.car_door = math.max(1, math.floor(tonumber(patch.doorScrap))) end
    if tonumber(patch.wheelScrap) then ch.scrapYield.car_wheel = math.max(1, math.floor(tonumber(patch.wheelScrap))) end
    if tonumber(patch.hoodScrap) then ch.scrapYield.car_hood = math.max(1, math.floor(tonumber(patch.hoodScrap))) end
    if tonumber(patch.trunkScrap) then ch.scrapYield.car_trunk = math.max(1, math.floor(tonumber(patch.trunkScrap))) end
    ch.yieldVersion = 2
    FXRobbery.saveSettings()
    return true, 'Araç parçalama ayarları kaydedildi.'
end)

lib.callback.register('fxrob:admin:chopTargetAction', function(src, payload)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(payload) ~= 'table' then return false, 'Geçersiz veri.' end
    local ch = FXRobbery.settings.chopshop
    ch.targets = ch.targets or {}
    local act = payload.action
    local idx = tonumber(payload.index)

    local ped = GetPlayerPed(src)
    if ped == 0 or not DoesEntityExist(ped) then return false, 'Konum alınamadı.' end
    local veh = GetVehiclePedIsIn(ped, false)
    local ent = (veh and veh ~= 0 and DoesEntityExist(veh)) and veh or ped
    local ec = GetEntityCoords(ent)
    local eh = GetEntityHeading(ent)
    local pc = GetEntityCoords(ped)

    if act == 'add' then
        local lbl = tostring(payload.label or ''):gsub('^%s*(.-)%s*$', '%1')
        if lbl == '' then lbl = ('Hedef Nokta #%d'):format(#ch.targets + 1) end
        ch.targets[#ch.targets + 1] = {
            label = lbl,
            car = { x = ec.x, y = ec.y, z = ec.z, w = eh },
            signal = { x = pc.x, y = pc.y, z = pc.z },
        }
        ch.targetsVersion = 2
        FXRobbery.saveSettings()
        return true, ('"%s" hedefi eklendi (araç ve sinyal konumu şimdiki yerin olarak ayarlandı).'):format(lbl)
    elseif act == 'setCar' and idx and ch.targets[idx] then
        ch.targets[idx].car = { x = ec.x, y = ec.y, z = ec.z, w = eh }
        ch.targetsVersion = 2
        FXRobbery.saveSettings()
        return true, ('"%s" araç çıkma konumu güncellendi.'):format(ch.targets[idx].label or ('#' .. idx))
    elseif act == 'setSignal' and idx and ch.targets[idx] then
        ch.targets[idx].signal = { x = pc.x, y = pc.y, z = pc.z }
        ch.targetsVersion = 2
        FXRobbery.saveSettings()
        return true, ('"%s" anahtar/sinyal alma konumu güncellendi.'):format(ch.targets[idx].label or ('#' .. idx))
    elseif act == 'delete' and idx and ch.targets[idx] then
        if #ch.targets <= 1 then
            return false, 'En az 1 hedef nokta kalmalıdır.'
        end
        local removed = table.remove(ch.targets, idx)
        ch.targetsVersion = 2
        FXRobbery.saveSettings()
        return true, ('"%s" hedefi silindi.'):format((removed and removed.label) or ('#' .. idx))
    end
    return false, 'Geçersiz işlem.'
end)

lib.callback.register('fxrob:admin:fenceGet', function(src)
    if not FXRobbery.isAdmin(src) then return nil end
    return FXRobbery.settings.fence
end)

lib.callback.register('fxrob:admin:fenceToggle', function(src)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local f = FXRobbery.settings.fence
    f.enabled = not (f.enabled ~= false)
    FXRobbery.saveSettings()
    return true, f.enabled and 'Alıcı NPC aktif edildi.' or 'Alıcı NPC kapatıldı.'
end)

lib.callback.register('fxrob:admin:fenceSetNpc', function(src)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local ped = GetPlayerPed(src)
    if ped == 0 or not DoesEntityExist(ped) then return false, 'Konum alınamadı.' end
    local c = GetEntityCoords(ped)
    local h = GetEntityHeading(ped)
    local f = FXRobbery.settings.fence
    f.npc = f.npc or { name = 'Eskici / Karanlık Alıcı', model = 'a_m_m_salton_03' }
    f.npc.x = c.x
    f.npc.y = c.y
    f.npc.z = c.z - 1.0
    f.npc.w = h
    FXRobbery.saveSettings()
    return true, 'Alıcı NPC konumu güncellendi.'
end)

lib.callback.register('fxrob:admin:fenceItemAction', function(src, payload)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(payload) ~= 'table' then return false, 'Geçersiz veri.' end
    local f = FXRobbery.settings.fence
    f.items = f.items or {}
    local act = payload.action
    local idx = tonumber(payload.index)

    if act == 'add' then
        local itemId = tostring(payload.item or ''):gsub('^%s*(.-)%s*$', '%1'):lower()
        local label = tostring(payload.label or ''):gsub('^%s*(.-)%s*$', '%1')
        local price = math.max(1, math.floor(tonumber(payload.price) or 0))
        if itemId == '' then return false, 'Geçerli bir item ID gir.' end
        if label == '' then label = itemId end
        for i = 1, #f.items do
            if f.items[i].item == itemId then
                f.items[i].label = label
                f.items[i].price = price
                FXRobbery.saveSettings()
                return true, ('"%s" güncellendi ($%d).'):format(label, price)
            end
        end
        f.items[#f.items + 1] = { item = itemId, label = label, price = price }
        FXRobbery.saveSettings()
        return true, ('"%s" (%s) $%d fiyatla eklendi.'):format(label, itemId, price)
    elseif act == 'edit' and idx and f.items[idx] then
        local label = tostring(payload.label or ''):gsub('^%s*(.-)%s*$', '%1')
        local price = math.max(1, math.floor(tonumber(payload.price) or 0))
        if label ~= '' then f.items[idx].label = label end
        f.items[idx].price = price
        FXRobbery.saveSettings()
        return true, ('"%s" güncellendi ($%d).'):format(f.items[idx].label, price)
    elseif act == 'delete' and idx and f.items[idx] then
        local rem = table.remove(f.items, idx)
        FXRobbery.saveSettings()
        return true, ('"%s" listeden kaldırıldı.'):format((rem and rem.label) or ('#' .. idx))
    end
    return false, 'Geçersiz işlem.'
end)

lib.callback.register('fxrob:admin:forgerSetNpc', function(src)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    local ped = GetPlayerPed(src)
    if ped == 0 or not DoesEntityExist(ped) then return false, 'Konum alınamadı.' end
    local c = GetEntityCoords(ped)
    local h = GetEntityHeading(ped)
    local fg = FXRobbery.settings.forger
    fg.npc = fg.npc or { name = 'Kalpazan', model = 'g_m_m_chemwork_01' }
    fg.npc.x = c.x
    fg.npc.y = c.y
    fg.npc.z = c.z - 1.0
    fg.npc.w = h
    FXRobbery.saveSettings()
    return true, 'Kalpazan NPC konumu güncellendi.'
end)

lib.callback.register('fxrob:admin:saveForger', function(src, patch)
    if not FXRobbery.isAdmin(src) then return false, 'Yetkin yok.' end
    if type(patch) ~= 'table' then return false, 'Geçersiz veri.' end
    local fg = FXRobbery.settings.forger
    if type(patch.enabled) == 'boolean' then fg.enabled = patch.enabled end
    if tonumber(patch.requiredCount) then fg.requiredCount = math.max(1, math.floor(tonumber(patch.requiredCount))) end
    if tonumber(patch.craftDelayMinutes) then fg.craftDelayMinutes = math.max(1, math.floor(tonumber(patch.craftDelayMinutes))) end
    if type(patch.rewardItem) == 'string' and patch.rewardItem ~= '' then fg.rewardItem = patch.rewardItem:gsub('^%s*(.-)%s*$', '%1'):lower() end
    if tonumber(patch.rewardCount) then fg.rewardCount = math.max(1, math.floor(tonumber(patch.rewardCount))) end
    FXRobbery.saveSettings()
    return true, 'Kalpazan ayarları kaydedildi.'
end)
