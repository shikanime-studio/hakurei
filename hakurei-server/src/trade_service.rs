//! TradeService: what players carry, and what they give each other.

use std::time::Instant;

use hakurei_content::{ItemKind, find_item, find_zone};
use tonic::{Request, Response, Status};

use crate::bags::{BagStore, Items};
use crate::locations::LocationStore;
use crate::social::{SocialServiceImpl, storage_failed};
use crate::trades::{Refusal, TradeError, TradeStore};
use crate::world::social_event::Event;
use crate::world::trade_service_server::TradeService;
use crate::world::{
    AgreeTradeRequest, AnswerTradeRequest, AskTradeRequest, AskTradeResponse, Bag, BagChanged,
    CancelTradeRequest, CraftRequest, Feature, GetBagRequest, GetTradeRequest, OfferTradeRequest,
    Stack, TradeChanged, TradeDeclined, TradeView,
};

#[derive(Clone)]
pub struct TradeServiceImpl {
    /// Who the players are, and how to tell them something.
    pub social: SocialServiceImpl,
    pub bags: BagStore,
    pub trades: TradeStore,
    /// Items are made in their region.
    pub locations: LocationStore,
}

impl From<TradeError> for Status {
    fn from(e: TradeError) -> Self {
        let refusal = match e {
            TradeError::Database(e) => return storage_failed(e),
            TradeError::Refused(refusal) => refusal,
        };
        match refusal {
            Refusal::NoDatabase => Status::unimplemented("this server has no trades"),
            Refusal::Trading => Status::failed_precondition("finish your other trade first"),
            Refusal::OtherTrading => {
                Status::failed_precondition("they are trading with somebody else")
            }
            Refusal::NotAsked => Status::not_found("they do not ask any more"),
            Refusal::NoTrade => Status::failed_precondition("the trade is over"),
            Refusal::Missing => Status::failed_precondition("somebody has less than they offer"),
            Refusal::Changed => Status::aborted("the offer has changed, look at it again"),
        }
    }
}

fn stacks(items: Items) -> Vec<Stack> {
    let stack = |(item, count)| Stack { item, count };
    items.into_iter().map(stack).collect()
}

/// Every item once, and only those that exist.
fn offered(stacks: Vec<Stack>) -> Result<Items, Status> {
    let mut items = Items::new();
    for Stack { item, count } in stacks {
        if find_item(&item).is_none() || count == 0 {
            return Err(Status::invalid_argument("there is no such item to offer"));
        }
        if items.insert(item, count).is_some() {
            return Err(Status::invalid_argument("an item is offered twice"));
        }
    }
    Ok(items)
}

impl TradeServiceImpl {
    async fn view(&self, player: i64) -> Result<Response<TradeView>, Status> {
        let view = self.read(player).await.map_err(storage_failed)?;
        Ok(Response::new(view))
    }

    async fn read(&self, player: i64) -> Result<TradeView, sqlx::Error> {
        let accounts = &self.social.accounts;
        let mut view = TradeView::default();
        if let Some(trade) = self.trades.of(player).await? {
            let other = accounts.by_number(&[trade.other.player]).await?.pop();
            view.with = other.map(|(_, other)| other.into());
            view.revision = trade.revision as u64;
            view.own = stacks(trade.own.items);
            view.theirs = stacks(trade.other.items);
            view.agreed = trade.own.agreed;
            view.they_agreed = trade.other.agreed;
        }
        let mut asking = self.trades.asking(player).await?;
        let blocked = self.social.blocks.blocked_by(player).await?;
        asking.retain(|host| !blocked.contains(host));
        let asking = accounts.by_number(&asking).await?;
        view.asking = asking
            .into_iter()
            .map(|(_, player)| player.into())
            .collect();
        Ok(view)
    }

    async fn trade_changed(&self, players: [i64; 2]) {
        let changed = Event::TradeChanged(TradeChanged {});
        self.social.tell(players.to_vec(), changed).await;
    }
}

#[async_trait::async_trait]
impl TradeService for TradeServiceImpl {
    async fn get_bag(&self, request: Request<GetBagRequest>) -> Result<Response<Bag>, Status> {
        let (subject, _) = self.social.caller(&request).await?;
        let items = self.bags.load(&subject).await.map_err(storage_failed)?;
        Ok(Response::new(Bag {
            items: stacks(items),
        }))
    }

    async fn craft(&self, request: Request<CraftRequest>) -> Result<Response<Bag>, Status> {
        let (subject, _) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Crafting, &subject)
            .await?;
        let item = find_item(&request.get_ref().item)
            .filter(|item| matches!(item.kind, ItemKind::Craft { .. }))
            .ok_or_else(|| Status::invalid_argument("nobody can make that"))?;
        let standing = self.locations.load(&subject).await;
        if standing.map_err(storage_failed)?.spot.zone.id != item.zone {
            let place = find_zone(item.zone).map_or(item.zone, |zone| zone.name);
            let why = format!("{} is made in this region: {place}", item.name);
            return Err(Status::failed_precondition(why));
        }
        if !self
            .bags
            .craft(&subject, item)
            .await
            .map_err(storage_failed)?
        {
            return Err(Status::failed_precondition("you lack materials for that"));
        }
        self.get_bag(request.map(|_| GetBagRequest {})).await
    }

    async fn get_trade(
        &self,
        request: Request<GetTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        self.view(player.number).await
    }

    async fn ask_trade(
        &self,
        request: Request<AskTradeRequest>,
    ) -> Result<Response<AskTradeResponse>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        self.social.patience.spend(player.number, Instant::now())?;
        let guest = self
            .social
            .present(request.into_inner().name.trim())
            .await?;
        if guest.number == player.number {
            return Err(Status::invalid_argument("you cannot trade with yourself"));
        }
        if !self.social.reaches(&player, &guest).await? {
            return Ok(Response::new(AskTradeResponse {}));
        }
        self.trades.ask(player.number, guest.number).await?;
        let changed = Event::TradeChanged(TradeChanged {});
        self.social.tell(vec![guest.number], changed).await;
        Ok(Response::new(AskTradeResponse {}))
    }

    async fn answer_trade(
        &self,
        request: Request<AnswerTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let AnswerTradeRequest { from, accept } = request.into_inner();
        let (host, guest) = (from as i64, player.number);
        if accept {
            self.social
                .features
                .require(Feature::Trading, &subject)
                .await?;
            self.trades.accept(host, guest).await?;
            self.trade_changed([host, guest]).await;
        } else if self.trades.decline(host, guest).await? {
            let by = Some(player.into());
            let declined = Event::TradeDeclined(TradeDeclined { by });
            self.social.tell(vec![host], declined).await;
        }
        self.view(guest).await
    }

    async fn offer_trade(
        &self,
        request: Request<OfferTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        let items = offered(request.into_inner().items)?;
        let other = self.trades.offer(player.number, items).await?;
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }

    async fn agree_trade(
        &self,
        request: Request<AgreeTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        self.social
            .features
            .require(Feature::Trading, &subject)
            .await?;
        let revision = request.into_inner().revision as i64;
        let (other, over) = self.trades.agree(player.number, revision).await?;
        if over {
            let changed = Event::BagChanged(BagChanged {});
            self.social.tell(vec![player.number, other], changed).await;
        }
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }

    async fn cancel_trade(
        &self,
        request: Request<CancelTradeRequest>,
    ) -> Result<Response<TradeView>, Status> {
        let (_, player) = self.social.caller(&request).await?;
        let other = self.trades.cancel(player.number).await?;
        self.trade_changed([player.number, other]).await;
        self.view(player.number).await
    }
}
