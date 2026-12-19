FXRobHouseServer = FXRobHouseServer or {}

local sharedConfig = require 'config.shared'
local houseCooldowns = {}
local activeHouses = {}
local lastHouseId = nil
local lastInteriorIdx = nil

FXRobHouseServer.getHouseById = function(houseId)
    local houses = sharedConfig.houseRobbery and sharedConfig.houseRobbery.houses or {}
    for i = 1, #houses do
        if houses[i].id == houseId then return houses[i] end
    end
    return nil
end

FXRobHouseServer.pickHouse = function()
    local houses = sharedConfig.houseRobbery and sharedConfig.houseRobbery.houses or {}
    if #houses == 0 then return nil end
    local now = os.time()
    local pool = {}
    for i = 1, #houses do
        local h = houses[i]
        if (houseCooldowns[h.id] or 0) <= now and (#houses == 1 or h.id ~= lastHouseId) then
            pool[#pool + 1] = h
        end
    end
    if #pool == 0 then pool = houses end
    local picked = pool[math.random(1, #pool)]
    if picked then lastHouseId = picked.id end
    return picked
end

FXRobHouseServer.findLockpick = function(src)
    local items = (sharedConfig.houseRobbery and sharedConfig.houseRobbery.lockpickItems) or { 'lockpick', 'advancedlockpick' }
    for i = 1, #items do
        local cnt = exports.ox_inventory:Search(src, 'count', items[i]) or 0
        if cnt > 0 then return items[i] end
    end
    return nil
end

FXRobHouseServer.pickInterior = function()
    local list = (sharedConfig.houseRobbery and sharedConfig.houseRobbery.interiors) or {}
    if #list == 0 then return nil end
    local pool = {}
    for i = 1, #list do
        if #list == 1 or i ~= lastInteriorIdx then
            pool[#pool + 1] = i
        end
    end
    local idx = pool[math.random(1, #pool)]
    lastInteriorIdx = idx
    return list[idx]
end

FXRobHouseServer.pickSpots = function(interior, count)
    local all = (interior and interior.spots) or {}
    local idxs = {}
    for i = 1, #all do idxs[i] = i end
    for i = #idxs, 2, -1 do
        local j = math.random(1, i)
        idxs[i], idxs[j] = idxs[j], idxs[i]
    end
    local out = {}
    local lim = math.min(count or 6, #idxs)
    for i = 1, lim do
        local sp = all[idxs[i]]
        out[#out + 1] = {
            idx = i,
            type = sp.type or 'cabin',
            label = sp.label,
            x = sp.coords.x,
            y = sp.coords.y,
            z = sp.coords.z,
            searched = false,
        }
    end
    return out
end

lib.callback.register('fxrob:server:houseUnlockStart', function(src, houseId)
    local house = FXRobHouseServer.getHouseById(houseId)
    if not house then return false, 'Geçersiz ev.' end

    local ok, err = FXRobbery.canStart(src, 'house')
    if not ok then return false, err end

    local entry = FXRobbery.getEntry(src)
    if entry and entry.assignedHouseId and entry.assignedHouseId ~= houseId then
        return false, 'Bu soygun sözleşmesi başka bir Vinewood evi için atanmış.'
    end

    if activeHouses[src] and activeHouses[src].houseId == houseId then
        local ex = activeHouses[src].exit
        return true, { alreadyOpen = true, house = house, exit = ex, spots = activeHouses[src].spots }
    end

    local lpItem = FXRobHouseServer.findLockpick(src)
    if not lpItem then
        return false, 'Kapıyı zorlamak için üzerinde maymuncuk (lockpick) bulunmalı.'
    end

    local now = os.time()
    if (houseCooldowns[houseId] or 0) > now then
        local left = math.max(1, math.ceil((houseCooldowns[houseId] - now) / 60))
        return false, ('Bu Vinewood evi yakın zamanda soyuldu (%d dk).'):format(left)
    end

    local cfg = sharedConfig.houseRobbery or {}
    return true, {
        alreadyOpen = false,
        lpItem = lpItem,
        pins = cfg.lockpickPins or 4,
    }
end)

lib.callback.register('fxrob:server:houseUnlockFinish', function(src, houseId, success, lpItem)
    local house = FXRobHouseServer.getHouseById(houseId)
    if not house then return { ok = false, message = 'Geçersiz ev.' } end
    local cfg = sharedConfig.houseRobbery or {}

    if lpItem then
        exports.ox_inventory:RemoveItem(src, lpItem, 1)
    end

    if not success then
        return { ok = false, message = 'Kilit açılamadı, maymuncuk kırıldı!' }
    end

    local started, sErr = FXRobbery.startContract(src, 'house', house.coords)
    if not started then return { ok = false, message = sErr or 'Soygun başlatılamadı.' } end

    local rCfg = FXRobbery.getRobberyCfg('house', FXRobbery.getLeaderCidBySrc(src)) or {}
    local minCash = tonumber(rCfg.rewardCashMin) or 1200
    local maxCash = math.max(minCash, tonumber(rCfg.rewardCashMax) or 2800)
    local totalCash = math.random(minCash, maxCash)
    local interior = FXRobHouseServer.pickInterior()
    if not interior then return { ok = false, message = 'İç mekan bulunamadı.' } end
    local spots = FXRobHouseServer.pickSpots(interior, cfg.searchSpotsCount or 6)
    local ex = interior.exit
    local exitTbl = { x = ex.x, y = ex.y, z = ex.z, w = ex.w }

    houseCooldowns[houseId] = os.time() + (cfg.houseCooldownSec or 1200)
    activeHouses[src] = {
        houseId = houseId,
        house = house,
        exit = exitTbl,
        spots = spots,
        searchedCount = 0,
        totalCash = totalCash,
        paidCash = 0,
        completed = false,
    }

    SetPlayerRoutingBucket(src, house.bucket or 700)
    return {
        ok = true,
        exit = exitTbl,
        spots = spots,
        searchMs = cfg.searchMs or 4500,
    }
end)

lib.callback.register('fxrob:server:houseSearchSpot', function(src, spotIdx)
    local session = activeHouses[src]
    if not session then return { ok = false, message = 'Aktif ev soygunun yok.' } end
    local sp = session.spots[spotIdx]
    if not sp or sp.searched then return { ok = false, message = 'Bu nokta zaten arandı.' } end

    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end

    sp.searched = true
    session.searchedCount = session.searchedCount + 1
    local remainingSpots = #session.spots - session.searchedCount + 1
    local remainingCash = math.max(0, session.totalCash - session.paidCash)
    local share = remainingSpots <= 1 and remainingCash or math.floor(remainingCash / remainingSpots)
    session.paidCash = session.paidCash + share
    if share > 0 then
        player.Functions.AddMoney('cash', share, 'fx_robbery_house_loot')
    end

    local hCfg = sharedConfig.houseRobbery or {}
    local bonusText = ''
    if math.random(1, 100) <= (hCfg.lootItemChance or 70) then
        local pool = hCfg.furnitureLoot and hCfg.furnitureLoot[sp.type or 'cabin']
        if type(pool) == 'table' and #pool > 0 then
            local pick = pool[math.random(1, #pool)]
            if exports.ox_inventory:AddItem(src, pick, 1) then
                bonusText = (' + 1x %s'):format(FXRobbery.getItemLabel(pick))
            end
        end
    end

    local finishedAll = session.searchedCount >= #session.spots
    if finishedAll and not session.completed then
        session.completed = true
        FXRobbery.completeContract(src, 'house', true)
        return {
            ok = true,
            cash = share,
            completed = true,
            message = ('Tüm noktalar temizlendi! +$%d%s ve ortak ganimet kazandın. Çıkış kapısından çıkabilirsin.'):format(share, bonusText),
        }
    end

    return {
        ok = true,
        cash = share,
        completed = false,
        message = ('Noktadan $%d%s buldun (%d/%d).'):format(share, bonusText, session.searchedCount, #session.spots),
    }
end)

lib.callback.register('fxrob:server:houseExit', function(src)
    local session = activeHouses[src]
    SetPlayerRoutingBucket(src, 0)
    if not session then return { ok = true } end

    local door = session.house.coords
    local minSpots = (sharedConfig.houseRobbery and sharedConfig.houseRobbery.minSpotsToComplete) or 3
    if not session.completed and session.searchedCount >= minSpots then
        session.completed = true
        FXRobbery.completeContract(src, 'house', true)
    end
    activeHouses[src] = nil
    return {
        ok = true,
        coords = { x = door.x, y = door.y, z = door.z },
        completed = session.completed,
    }
end)

AddEventHandler('playerDropped', function()
    local src = source
    activeHouses[src] = nil
end)
