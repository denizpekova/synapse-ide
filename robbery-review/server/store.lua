FXRobStoreServer = FXRobStoreServer or {}

local sharedConfig = require 'config.shared'
local registerCooldowns = {}
local safeCooldowns = {}
local safePins = {}
local activeRegisters = {}
local activeSafes = {}

FXRobStoreServer.regKey = function(c)
    return ('reg_%d_%d'):format(math.floor((c.x or 0) * 2), math.floor((c.y or 0) * 2))
end

FXRobStoreServer.nearestSafe = function(coords)
    local safes = sharedConfig.storeRobbery and sharedConfig.storeRobbery.safes or {}
    local best, bestDist = nil, 45.0
    local p = vec3(coords.x + 0.0, coords.y + 0.0, coords.z + 0.0)
    for i = 1, #safes do
        local d = #(p - safes[i].coords)
        if d < bestDist then
            bestDist = d
            best = safes[i]
        end
    end
    return best
end

FXRobStoreServer.ensurePin = function(safeId)
    if not safePins[safeId] then
        safePins[safeId] = ('%04d'):format(math.random(1000, 9999))
    end
    return safePins[safeId]
end

lib.callback.register('fxrob:server:storeRegStart', function(src, coords)
    if type(coords) ~= 'table' or not coords.x then return false, 'Geçersiz yazar kasa konumu.' end
    local ok, err = FXRobbery.canStart(src, 'store')
    if not ok then return false, err end

    local safe = FXRobStoreServer.nearestSafe(coords)
    local entry = FXRobbery.getEntry(src)
    if entry and safe then
        if entry.lockedSafeId and entry.lockedSafeId ~= safe.id then
            return false, 'Aktif soygun sözleşmen başka bir markette başladı, farklı market soyamazsın.'
        end
        if (entry.registersRobbed or 0) >= 2 then
            return false, 'Bu marketteki yazar kasaları yeterince soydun, arka odadaki çelik kasaya geç.'
        end
    end

    local rKey = FXRobStoreServer.regKey(coords)
    local now = os.time()
    if activeRegisters[rKey] then
        return false, 'Bu yazar kasa şu anda başka biri tarafından soyuluyor.'
    end
    if (registerCooldowns[rKey] or 0) > now then
        local left = math.ceil((registerCooldowns[rKey] - now) / 60)
        return false, ('Bu yazar kasa yakın zamanda soyuldu (%d dk).'):format(math.max(1, left))
    end

    local started, sErr = FXRobbery.startContract(src, 'store', vec3(coords.x, coords.y, coords.z))
    if not started then return false, sErr end

    entry = FXRobbery.getEntry(src)
    if entry and safe and not entry.lockedSafeId then
        entry.lockedSafeId = safe.id
    end

    activeRegisters[rKey] = { src = src, coords = coords }
    local cfg = sharedConfig.storeRobbery or {}
    return true, {
        key = rKey,
        pins = cfg.registerPins or 4,
        grabMs = cfg.registerGrabMs or 7500,
    }
end)

lib.callback.register('fxrob:server:storeRegFinish', function(src, rKey, success)
    local rec = rKey and activeRegisters[rKey]
    if not rec or rec.src ~= src then
        return { ok = false, message = 'Geçersiz kasa oturumu.' }
    end
    activeRegisters[rKey] = nil
    if not success then
        return { ok = false, message = 'Kasa kilidi kırılamadı.' }
    end

    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end

    local cfg = sharedConfig.storeRobbery or {}
    local rCfg = FXRobbery.getRobberyCfg('store', FXRobbery.getLeaderCidBySrc(src)) or {}
    registerCooldowns[rKey] = os.time() + (cfg.registerCooldownSec or 900)

    local cMin = tonumber(rCfg.registerCashMin) or cfg.registerCashMin or 600
    local cMax = math.max(cMin, tonumber(rCfg.registerCashMax) or cfg.registerCashMax or 1400)
    local cash = math.random(cMin, cMax)
    player.Functions.AddMoney('cash', cash, 'fx_robbery_store_register')

    local entry = FXRobbery.getEntry(src)
    if entry then
        entry.registersRobbed = (entry.registersRobbed or 0) + 1
    end

    local safe = FXRobStoreServer.nearestSafe(rec.coords)
    local droppedPin = nil
    local safeId = nil
    if safe and math.random(1, 100) <= (cfg.codeDropChance or 85) then
        safeId = safe.id
        droppedPin = FXRobStoreServer.ensurePin(safe.id)
    end

    return {
        ok = true,
        cash = cash,
        safeId = safeId,
        safeLabel = safe and safe.label or nil,
        pin = droppedPin,
    }
end)

lib.callback.register('fxrob:server:storeHackPin', function(src, safeId)
    local ok, err = FXRobbery.canStart(src, 'store')
    if not ok then return { ok = false, message = err } end
    local pin = FXRobStoreServer.ensurePin(safeId)
    return { ok = true, pin = pin }
end)

lib.callback.register('fxrob:server:storeSafeStart', function(src, safeId, coords)
    local ok, err = FXRobbery.canStart(src, 'store')
    if not ok then return false, err end

    local entry = FXRobbery.getEntry(src)
    if entry and entry.lockedSafeId and entry.lockedSafeId ~= safeId then
        return false, 'Aktif soygun sözleşmen başka bir markette başladı, bu kasayı açamazsın.'
    end

    local now = os.time()
    if activeSafes[safeId] and activeSafes[safeId] ~= src then
        return false, 'Bu çelik kasa şu anda başka biri tarafından açılıyor.'
    end
    if (safeCooldowns[safeId] or 0) > now then
        local left = math.ceil((safeCooldowns[safeId] - now) / 60)
        return false, ('Bu çelik kasa yakın zamanda soyuldu (%d dk).'):format(math.max(1, left))
    end

    local started, sErr = FXRobbery.startContract(src, 'store', coords and vec3(coords.x, coords.y, coords.z) or nil)
    if not started then return false, sErr end

    entry = FXRobbery.getEntry(src)
    if entry and not entry.lockedSafeId then
        entry.lockedSafeId = safeId
    end

    activeSafes[safeId] = src
    local pin = FXRobStoreServer.ensurePin(safeId)
    local cfg = sharedConfig.storeRobbery or {}
    return true, {
        safeId = safeId,
        pin = pin,
        grabMs = cfg.safeGrabMs or 9500,
    }
end)

lib.callback.register('fxrob:server:storeSafeFinish', function(src, safeId, success)
    if activeSafes[safeId] ~= src then
        return { ok = false, message = 'Geçersiz kasa oturumu.' }
    end
    activeSafes[safeId] = nil
    if not success then
        return { ok = false, message = 'Çelik kasa açılamadı.' }
    end

    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end

    local cfg = sharedConfig.storeRobbery or {}
    local rCfg = FXRobbery.getRobberyCfg('store', FXRobbery.getLeaderCidBySrc(src)) or {}
    safeCooldowns[safeId] = os.time() + (cfg.safeCooldownSec or 1200)
    safePins[safeId] = nil

    local sMin = tonumber(rCfg.rewardCashMin) or cfg.safeCashMin or 2500
    local sMax = math.max(sMin, tonumber(rCfg.rewardCashMax) or cfg.safeCashMax or 5000)
    local cash = math.random(sMin, sMax)
    player.Functions.AddMoney('cash', cash, 'fx_robbery_store_safe')
    FXRobbery.completeContract(src, 'store', true)

    return {
        ok = true,
        cash = cash,
        message = ('Çelik kasa boşaltıldı! $%d nakit + özel ganimet kazandın.'):format(cash),
    }
end)

AddEventHandler('playerDropped', function()
    local src = source
    for k, v in pairs(activeRegisters) do
        if v.src == src then activeRegisters[k] = nil end
    end
    for k, v in pairs(activeSafes) do
        if v == src then activeSafes[k] = nil end
    end
end)
