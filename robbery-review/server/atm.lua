FXRobbery = FXRobbery or {}

local sharedConfig = require 'config.shared'
local atmCooldowns = {}
local atmBusy = {}
local activeAtmBySrc = {}

FXRobbery.atmKey = function(coords)
    return ('%d:%d'):format(math.floor(coords.x / 2), math.floor(coords.y / 2))
end

FXRobbery.getAtmMethodCfg = function(method)
    local methods = sharedConfig.atmMethods or {}
    if method == 'rope' then return methods.rope end
    return methods.hack
end

lib.callback.register('fxrob:server:atmStart', function(src, coords, method)
    if type(coords) ~= 'table' or not coords.x or not coords.y or not coords.z then
        return false, 'Geçersiz ATM konumu.'
    end
    local mName = method == 'rope' and 'rope' or 'hack'
    local mCfg = FXRobbery.getAtmMethodCfg(mName)
    if not mCfg or mCfg.enabled == false then
        return false, 'Bu soygun yöntemi şu anda kapalı.'
    end

    local ped = GetPlayerPed(src)
    if ped == 0 or #(GetEntityCoords(ped) - vec3(coords.x, coords.y, coords.z)) > 4.0 then
        return false, 'ATM\'ye daha yakın olmalısın.'
    end

    if mCfg.requiredItem and mCfg.requiredItem ~= '' then
        local count = exports.ox_inventory:GetItemCount(src, mCfg.requiredItem) or 0
        if count < 1 then
            return false, ('Gerekli ekipman eksik: %s'):format(mCfg.requiredItem)
        end
    end

    local key = FXRobbery.atmKey(coords)
    local now = os.time()
    if atmBusy[key] and now - atmBusy[key] < 180 then
        return false, 'Bu ATM şu anda soyuluyor.'
    end
    if atmCooldowns[key] and now < atmCooldowns[key] then
        return false, 'Bu ATM yakın zamanda soyulmuş.'
    end

    local ok, err = FXRobbery.startContract(src, 'atm', vec3(coords.x, coords.y, coords.z))
    if not ok then return false, err end

    if mCfg.requiredItem and mCfg.requiredItem ~= '' and mCfg.consumeItem then
        exports.ox_inventory:RemoveItem(src, mCfg.requiredItem, 1)
    end

    atmBusy[key] = now
    local cfg = FXRobbery.getRobberyCfg('atm', FXRobbery.getLeaderCidBySrc(src)) or {}
    activeAtmBySrc[src] = { key = key, method = mName, cfg = FXRobbery.deepCopy(cfg) }
    return true, {
        duration = cfg.atmDurationMs or 10000,
        key = key,
        method = mName,
        methodCfg = mCfg,
    }
end)

lib.callback.register('fxrob:server:atmFinish', function(src, key, success)
    local session = activeAtmBySrc[src]
    activeAtmBySrc[src] = nil
    local useKey = type(key) == 'string' and key or (session and session.key)
    if type(useKey) == 'string' then
        atmBusy[useKey] = nil
    end
    if not success then
        FXRobbery.completeContract(src, 'atm', false)
        return false, 'ATM soygunu iptal edildi.'
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return false, 'Oyuncu bulunamadı.' end

    local cfg = session and session.cfg or FXRobbery.getRobberyCfg('atm', FXRobbery.getLeaderCidBySrc(src)) or {}
    local mName = session and session.method or 'hack'
    local mCfg = FXRobbery.getAtmMethodCfg(mName) or {}
    local mult = tonumber(mCfg.cashMultiplier) or 1.0
    local minC = tonumber(cfg.rewardCashMin) or 800
    local maxC = tonumber(cfg.rewardCashMax) or 1600
    local cash = math.floor(math.random(minC, math.max(minC, maxC)) * mult)
    if cash > 0 then
        player.Functions.AddMoney('cash', cash, 'fx_robbery_atm')
    end
    if type(useKey) == 'string' then
        atmCooldowns[useKey] = os.time() + ((cfg.cooldownMinutes or 10) * 60)
    end
    FXRobbery.completeContract(src, 'atm', true)
    local tag = mName == 'rope' and 'Halatlı ATM soygunu' or 'ATM hack soygunu'
    return true, ('%s tamamlandı! $%d nakit ve ganimet elde ettin.'):format(tag, cash)
end)

AddEventHandler('playerDropped', function()
    local src = source
    local session = activeAtmBySrc[src]
    if session then
        if session.key then atmBusy[session.key] = nil end
        activeAtmBySrc[src] = nil
    end
end)
