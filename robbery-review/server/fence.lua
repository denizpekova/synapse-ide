FXRobFenceServer = FXRobFenceServer or {}

FXRobFenceServer.buildMenuData = function(src)
    local cfg = FXRobbery.settings.fence
    if not cfg or cfg.enabled == false then return nil end
    local list = {}
    local totalVal = 0
    for i = 1, #(cfg.items or {}) do
        local it = cfg.items[i]
        local have = exports.ox_inventory:Search(src, 'count', it.item) or 0
        local price = math.max(1, math.floor(tonumber(it.price) or 0))
        totalVal = totalVal + (have * price)
        list[#list + 1] = {
            item = it.item,
            label = it.label or it.item,
            price = price,
            have = have,
        }
    end
    return {
        npcName = (cfg.npc and cfg.npc.name) or 'Eskici / Karanlık Alıcı',
        items = list,
        totalValue = totalVal,
    }
end

lib.callback.register('fxrob:server:getFenceConfig', function()
    return FXRobbery.settings.fence
end)

lib.callback.register('fxrob:server:getFenceMenu', function(src)
    return FXRobFenceServer.buildMenuData(src)
end)

lib.callback.register('fxrob:server:sellFenceItem', function(src, itemName, mode)
    local cfg = FXRobbery.settings.fence
    if not cfg or cfg.enabled == false then
        return { ok = false, message = 'Alıcı şu anda kapalı.' }
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end

    local target = nil
    for i = 1, #(cfg.items or {}) do
        if cfg.items[i].item == itemName then
            target = cfg.items[i]
            break
        end
    end
    if not target then
        return { ok = false, message = 'Bu eşya satın alınmıyor.' }
    end

    local have = exports.ox_inventory:Search(src, 'count', target.item) or 0
    if have < 1 then
        return { ok = false, message = 'Üzerinde bu eşyadan yok.', data = FXRobFenceServer.buildMenuData(src) }
    end

    local qty = (mode == 'all') and have or math.min(have, math.max(1, math.floor(tonumber(mode) or 1)))
    if not exports.ox_inventory:RemoveItem(src, target.item, qty) then
        return { ok = false, message = 'Eşya envanterden alınamadı.', data = FXRobFenceServer.buildMenuData(src) }
    end

    local unitPrice = math.max(1, math.floor(tonumber(target.price) or 0))
    local earned = qty * unitPrice
    player.Functions.AddMoney('cash', earned, 'fxrob-fence-sell')

    return {
        ok = true,
        message = ('%dx %s satıldı → +$%d'):format(qty, target.label or target.item, earned),
        data = FXRobFenceServer.buildMenuData(src),
    }
end)

lib.callback.register('fxrob:server:sellFenceAll', function(src)
    local cfg = FXRobbery.settings.fence
    if not cfg or cfg.enabled == false then
        return { ok = false, message = 'Alıcı şu anda kapalı.' }
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end

    local totalQty = 0
    local totalEarned = 0
    for i = 1, #(cfg.items or {}) do
        local it = cfg.items[i]
        local have = exports.ox_inventory:Search(src, 'count', it.item) or 0
        if have > 0 then
            if exports.ox_inventory:RemoveItem(src, it.item, have) then
                local unitPrice = math.max(1, math.floor(tonumber(it.price) or 0))
                totalQty = totalQty + have
                totalEarned = totalEarned + (have * unitPrice)
            end
        end
    end

    if totalQty == 0 then
        return { ok = false, message = 'Üzerinde satılabilecek hiçbir eşya yok.', data = FXRobFenceServer.buildMenuData(src) }
    end

    player.Functions.AddMoney('cash', totalEarned, 'fxrob-fence-sell-all')
    return {
        ok = true,
        message = ('Toplam %d adet eşya satıldı → +$%d nakit!'):format(totalQty, totalEarned),
        data = FXRobFenceServer.buildMenuData(src),
    }
end)

local forgerOrders = {}

FXRobFenceServer.buildForgerMenu = function(src)
    local fg = FXRobbery.settings.forger
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return nil end
    local cid = player.PlayerData.citizenid
    local ord = forgerOrders[cid]
    if not ord and (not fg or fg.enabled == false) then return nil end
    fg = fg or {}

    local accepted = fg.acceptedItems or { 'antique_vase', 'ancient_relic', 'royal_painting', '10kgoldchain', 'diamond_ring', 'rolex' }
    local items = {}
    local totalHave = 0
    for i = 1, #accepted do
        local name = accepted[i]
        local cnt = exports.ox_inventory:Search(src, 'count', name) or 0
        totalHave = totalHave + cnt
        items[#items + 1] = {
            item = name,
            label = FXRobbery.getItemLabel(name),
            have = cnt,
        }
    end

    local orderInfo = nil
    if ord then
        local left = math.max(0, ord.readyAt - os.time())
        orderInfo = {
            ready = left <= 0,
            secondsLeft = left,
            rewardLabel = FXRobbery.getItemLabel(ord.rewardItem),
            rewardCount = ord.rewardCount,
        }
    end

    return {
        npcName = (fg.npc and fg.npc.name) or 'Kalpazan',
        requiredCount = math.max(1, math.floor(tonumber(fg.requiredCount) or 15)),
        craftDelayMinutes = math.max(1, math.floor(tonumber(fg.craftDelayMinutes) or 10)),
        rewardItem = fg.rewardItem or 'heist_bomb',
        rewardLabel = FXRobbery.getItemLabel(fg.rewardItem or 'heist_bomb'),
        rewardCount = math.max(1, math.floor(tonumber(fg.rewardCount) or 1)),
        totalHave = totalHave,
        items = items,
        order = orderInfo,
    }
end

FXRobFenceServer.getForgerConfig = function(src)
    local fg = FXRobbery.settings.forger
    local player = FXRobbery.getPlayerBySrc(src)
    local ord = player and player.PlayerData and forgerOrders[player.PlayerData.citizenid]
    if ord and (not fg or fg.enabled == false) then
        local cfg = FXRobbery.deepCopy(fg or {})
        cfg.enabled = true
        cfg.npc = FXRobbery.deepCopy(ord.npc or (fg and fg.npc))
        return cfg
    end
    return fg
end

lib.callback.register('fxrob:server:getForgerConfig', function(src)
    return FXRobFenceServer.getForgerConfig(src)
end)

lib.callback.register('fxrob:server:getForgerMenu', function(src)
    return FXRobFenceServer.buildForgerMenu(src)
end)

lib.callback.register('fxrob:server:forgerSubmit', function(src)
    local fg = FXRobbery.settings.forger
    if not fg or fg.enabled == false then
        return { ok = false, message = 'Kalpazan şu anda çalışmıyor.' }
    end
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local cid = player.PlayerData.citizenid

    local existing = forgerOrders[cid]
    if existing then
        local left = math.max(0, existing.readyAt - os.time())
        if left <= 0 then
            return { ok = false, message = 'Önceki siparişin hazır! Önce "Hazır Bombayı Teslim Al" butonunu kullan.', data = FXRobFenceServer.buildForgerMenu(src) }
        end
        local m = math.floor(left / 60)
        local s = left % 60
        return { ok = false, message = ('Zaten aktif bir bomba siparişin var. Kalan süre: %d dk %d sn'):format(m, s), data = FXRobFenceServer.buildForgerMenu(src) }
    end

    local need = math.max(1, math.floor(tonumber(fg.requiredCount) or 15))
    local accepted = fg.acceptedItems or { 'antique_vase', 'ancient_relic', 'royal_painting', '10kgoldchain', 'diamond_ring', 'rolex' }
    local counts = {}
    local totalHave = 0
    for i = 1, #accepted do
        local name = accepted[i]
        local c = exports.ox_inventory:Search(src, 'count', name) or 0
        counts[i] = { item = name, count = c }
        totalHave = totalHave + c
    end

    if totalHave < need then
        return { ok = false, message = ('Yetersiz eser/mücevher! Gereken: %d adet · Üzerinde: %d adet'):format(need, totalHave), data = FXRobFenceServer.buildForgerMenu(src) }
    end

    local remaining = need
    for i = 1, #counts do
        if remaining <= 0 then break end
        local take = math.min(remaining, counts[i].count)
        if take > 0 then
            if exports.ox_inventory:RemoveItem(src, counts[i].item, take) then
                remaining = remaining - take
            end
        end
    end

    local delayMin = math.max(1, math.floor(tonumber(fg.craftDelayMinutes) or 10))
    forgerOrders[cid] = {
        readyAt = os.time() + (delayMin * 60),
        npc = FXRobbery.deepCopy(fg.npc),
        rewardItem = fg.rewardItem or 'heist_bomb',
        rewardCount = math.max(1, math.floor(tonumber(fg.rewardCount) or 1)),
    }

    return {
        ok = true,
        message = ('%d adet eser/mücevher teslim edildi! Bomban %d dakika içinde hazır olacak.'):format(need, delayMin),
        data = FXRobFenceServer.buildForgerMenu(src),
    }
end)

lib.callback.register('fxrob:server:forgerClaim', function(src)
    local fg = FXRobbery.settings.forger
    local player = FXRobbery.getPlayerBySrc(src)
    if not player then return { ok = false, message = 'Oyuncu bulunamadı.' } end
    local cid = player.PlayerData.citizenid
    local ord = forgerOrders[cid]
    if not ord and (not fg or fg.enabled == false) then
        return { ok = false, message = 'Kalpazan şu anda çalışmıyor.' }
    end
    if not ord then
        return { ok = false, message = 'Kalpazanda bekleyen bir bomba siparişin yok.', data = FXRobFenceServer.buildForgerMenu(src) }
    end
    local left = ord.readyAt - os.time()
    if left > 0 then
        local m = math.floor(left / 60)
        local s = left % 60
        return { ok = false, message = ('Bomba henüz hazırlanmadı! Kalan süre: %d dk %d sn'):format(m, s), data = FXRobFenceServer.buildForgerMenu(src) }
    end
    if not exports.ox_inventory:AddItem(src, ord.rewardItem, ord.rewardCount) then
        return { ok = false, message = 'Envanterinde yer yok!', data = FXRobFenceServer.buildForgerMenu(src) }
    end
    forgerOrders[cid] = nil
    local lbl = FXRobbery.getItemLabel(ord.rewardItem)
    return {
        ok = true,
        message = ('%dx %s teslim alındı!'):format(ord.rewardCount, lbl),
        data = FXRobFenceServer.buildForgerMenu(src),
    }
end)
